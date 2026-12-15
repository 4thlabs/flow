//! Every run that flow knows, each in its folder.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use tokio::sync::{Mutex as AsyncMutex, OwnedMappedMutexGuard, OwnedMutexGuard, watch};

use crate::run::{Opening, Run, RunError, absolute, in_file, new_folder, was_over};
use crate::runner::Runner;

/// The runs of a folder, by name. A run is named after its folder.
#[derive(Debug)]
pub struct Runs<R: Runner> {
    runner: R,
    workflows: PathBuf,
    folder: PathBuf,
    runs: Mutex<BTreeMap<String, Shared<R>>>,
    /// One run starts at a time, so that two never start in one worktree.
    starting: AsyncMutex<()>,
}

/// A run, or `None` while it is not there yet, or when it could not start.
type Shared<R> = Arc<AsyncMutex<Option<Run<R>>>>;

/// A run that one caller has alone, until it drops it.
pub type Held<R> = OwnedMappedMutexGuard<Option<Run<R>>, Run<R>>;

/// A run that went wrong, by its name, and why.
pub type Failure = (String, RunError);

/// The time before flow asks again for the end of an agent, when the runner could not tell it.
const AGAIN: Duration = Duration::from_secs(60);

impl<R: Runner> Runs<R> {
    /// Opens each run of `folder`, which is created when it is not there, with the workflows of the folder `workflows`.
    /// Each one then goes on alone. One that is over and cannot be opened is left out, and given with the reason.
    ///
    /// # Errors
    ///
    /// When `folder` cannot be created or read, or a run that is not over cannot be opened: its agent may still be at
    /// work, and flow would not know it.
    pub async fn open(
        runner: R,
        workflows: &Path,
        folder: &Path,
    ) -> Result<(Self, Vec<Failure>), RunError> {
        let (workflows, folder) = (absolute(workflows)?, absolute(folder)?);
        let mut opened = Vec::new();
        let mut broken = Vec::new();
        let mut left_out = Vec::new();

        for name in names(&folder).await.map_err(in_file(&folder))? {
            let folder = folder.join(&name);

            match Run::open(runner.clone(), &workflows, folder.clone()).await {
                Ok(run) => opened.push((name, run)),
                Err(error) if was_over(&folder).await => left_out.push((name, error)),
                Err(error) => broken.push((name, error)),
            }
        }

        if !broken.is_empty() {
            return Err(RunError::Broken(broken));
        }

        let runs = Self {
            runner,
            workflows,
            folder,
            runs: Mutex::default(),
            starting: AsyncMutex::default(),
        };

        for (name, run) in opened {
            let at_work = run.at_work();
            let run = Arc::new(AsyncMutex::new(Some(run)));

            runs.watch(&name, &run, at_work);
            runs.map().insert(name, run);
        }

        Ok((runs, left_out))
    }

    /// Starts a run, and gives its name.
    ///
    /// # Errors
    ///
    /// When another run works in the same worktree, or the run cannot start.
    pub async fn start(&self, mut opening: Opening) -> Result<String, RunError> {
        let _starting = self.starting.lock().await;

        opening.worktree = absolute(&opening.worktree)?;

        // A link may give one worktree two paths.
        let real = tokio::fs::canonicalize(&opening.worktree)
            .await
            .map_err(in_file(&opening.worktree))?;

        for (name, run) in self.all() {
            let run = run.lock().await;
            let Some(run) = run.as_ref().filter(|run| !run.is_over()) else {
                continue;
            };

            // A worktree that is gone is not this one.
            let other = tokio::fs::canonicalize(&run.opening().worktree).await;

            if other.is_ok_and(|other| other == real) {
                return Err(RunError::NotNow(format!(
                    "the run {name} is in this worktree already"
                )));
            }
        }

        let (name, folder) = new_folder(&self.folder, &name_of(&opening)).await?;
        let shared = Arc::new(AsyncMutex::new(None));
        let mut place = shared.lock().await;

        // Before its agent is there: its report may come at once, and then waits for the run.
        self.map().insert(name.clone(), Arc::clone(&shared));

        match Run::start(
            self.runner.clone(),
            &self.workflows,
            folder.clone(),
            opening,
        )
        .await
        {
            Ok(run) => {
                let at_work = run.at_work();

                *place = Some(run);
                self.watch(&name, &shared, at_work);
                Ok(name)
            }
            Err(error) => {
                self.map().remove(&name);

                // It is empty when nothing of the run was written. The error to tell is the first one.
                let _ = tokio::fs::remove_dir(&folder).await;

                Err(error)
            }
        }
    }

    /// The name of each run, in order.
    pub fn names(&self) -> Vec<String> {
        self.map().keys().cloned().collect()
    }

    /// The run `name`, for the caller alone until it drops it. It waits for who has it.
    pub async fn run(&self, name: &str) -> Option<Held<R>> {
        let run = Arc::clone(self.map().get(name)?);

        OwnedMutexGuard::try_map(run.lock_owned().await, Option::as_mut).ok()
    }

    /// Has the run `name` go on alone, until it is dropped: it acts on a report that flow had no time to act on, and sees
    /// each agent that ends.
    fn watch(&self, name: &str, run: &Shared<R>, mut at_work: watch::Receiver<Option<R::Session>>) {
        let (name, runner, run) = (name.to_owned(), self.runner.clone(), Arc::downgrade(run));

        tokio::spawn(async move {
            act(&name, &run, true).await;

            loop {
                let session = at_work.borrow_and_update().clone();
                let ended = async {
                    let Some(session) = session else {
                        return std::future::pending().await;
                    };

                    if let Err(error) = runner.ended(&session).await {
                        tracing::error!("{name}: {error}");
                    }
                };

                tokio::select! {
                    changed = at_work.changed() => if changed.is_err() {
                        return;
                    },
                    () = ended => {
                        // Out of the race: the change that it makes must not drop it halfway.
                        act(&name, &run, false).await;

                        // There is none when the runner could not tell.
                        let _ = tokio::time::timeout(AGAIN, at_work.changed()).await;
                    }
                }
            }
        });
    }

    /// Waits until no run is busy, and keeps each one from going on: flow can then stop.
    pub async fn close(&self) {
        // Never given back.
        std::mem::forget(self.starting.lock().await);

        for (_, run) in self.all() {
            std::mem::forget(run.lock_owned().await);
        }
    }

    fn all(&self) -> Vec<(String, Shared<R>)> {
        let runs = self.map();

        runs.iter()
            .map(|(name, run)| (name.clone(), Arc::clone(run)))
            .collect()
    }

    fn map(&self) -> MutexGuard<'_, BTreeMap<String, Shared<R>>> {
        // The map is whole at each step, whatever panicked.
        self.runs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Has the run `name` act on its last report, or else look at its agent, when it is still there. What goes wrong is
/// logged, as nobody asked for it.
async fn act<R: Runner>(name: &str, run: &Weak<AsyncMutex<Option<Run<R>>>>, is_report: bool) {
    let Some(run) = run.upgrade() else {
        return;
    };
    let mut run = run.lock().await;
    let Some(run) = run.as_mut() else {
        return;
    };
    let done = match is_report {
        true => run.advance().await,
        false => run.look().await,
    };

    if let Err(error) = done {
        tracing::error!("{name}: {error}");
    }
}

/// The name of a run of `opening`, such as `flow-12`, of characters that a path and a header both take.
fn name_of(opening: &Opening) -> String {
    let repo = opening.repo.rsplit('/').next().unwrap_or_default();
    let name = format!("{repo}-{}", opening.subject);

    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// The folders of `folder` that hold a run, in order.
async fn names(folder: &Path) -> io::Result<Vec<String>> {
    tokio::fs::create_dir_all(folder).await?;

    let mut entries = tokio::fs::read_dir(folder).await?;
    let mut names = Vec::new();

    while let Some(entry) = entries.next_entry().await? {
        if let Ok(name) = entry.file_name().into_string()
            && entry.path().is_dir()
            && tokio::fs::try_exists(entry.path().join(crate::run::KEPT)).await?
        {
            names.push(name);
        }
    }

    names.sort();
    Ok(names)
}
