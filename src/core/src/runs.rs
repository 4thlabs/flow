//! Every run that flow knows, each in its folder.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{Mutex as AsyncMutex, OwnedMappedMutexGuard, OwnedMutexGuard, watch};

use crate::news::News;
use crate::run::{Opening, Run, RunError, Status, absolute, in_file, new_folder, was_over};
use crate::runner::Runner;
use crate::turns::{Turn, Turns};

/// The runs of a folder, by name. A run is named after its folder.
#[derive(Debug)]
pub struct Runs<R: Runner> {
    runner: R,
    workflows: PathBuf,
    folder: PathBuf,
    runs: Mutex<BTreeMap<String, Shared<R>>>,
    /// One run starts at a time, so that two never start in one worktree.
    starting: AsyncMutex<()>,
    news: UnboundedSender<News>,
    turns: Mutex<BTreeMap<String, Turns>>,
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
    /// Each one then goes on alone, and tells its news to `news`. One that is over and cannot be opened is left out, and given with the reason.
    ///
    /// # Errors
    ///
    /// When `folder` cannot be created or read, or a run that is not over cannot be opened: its agent may still be at
    /// work, and flow would not know it.
    pub async fn open(
        runner: R,
        workflows: &Path,
        folder: &Path,
        news: UnboundedSender<News>,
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
            news,
            turns: Mutex::default(),
        };

        for (name, run) in opened {
            let (at_work, told) = (run.at_work(), mark(&run));

            runs.map_turns().insert(name.clone(), run.turns());

            let run = Arc::new(AsyncMutex::new(Some(run)));

            runs.watch(&name, &run, at_work, told);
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

        if let Some(worktree) = &mut opening.worktree {
            *worktree = absolute(worktree)?;
            self.refuse_taken(worktree).await?;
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
                let (at_work, told) = (run.at_work(), mark(&run));

                self.map_turns().insert(name.clone(), run.turns());
                *place = Some(run);
                self.watch(&name, &shared, at_work, told);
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

    /// Refuses `worktree` when a run that is not over works in it.
    async fn refuse_taken(&self, worktree: &Path) -> Result<(), RunError> {
        // A link may give one worktree two paths.
        let real = tokio::fs::canonicalize(worktree)
            .await
            .map_err(in_file(worktree))?;

        for (name, run) in self.all() {
            let run = run.lock().await;
            let Some(run) = run.as_ref().filter(|run| !run.is_over()) else {
                continue;
            };

            // A worktree that is gone is not this one.
            let Some(other) = run.worktree() else {
                continue;
            };
            let other = tokio::fs::canonicalize(other).await;

            if other.is_ok_and(|other| other == real) {
                return Err(RunError::NotNow(format!(
                    "the run {name} is in this worktree already"
                )));
            }
        }

        Ok(())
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

    /// Takes the end of a turn of `conversation` in the run `name`, and gives what to tell its agent, if anything. `None`
    /// when there is no such run.
    pub async fn turn_ended(
        &self,
        name: &str,
        conversation: &str,
        turn: Turn,
    ) -> Option<Result<Option<String>, RunError>> {
        // Before the run, which may be waiting for it to write to the agent.
        let turns = self.map_turns().get(name).cloned();

        if turns.is_some_and(|turns| turns.end(conversation)) {
            return Some(Ok(None));
        }

        Some(self.run(name).await?.turn_ended(conversation, turn).await)
    }

    /// The news of each run that waits for the maintainer.
    pub async fn waiting(&self) -> Vec<News> {
        let mut waiting = Vec::new();

        for (name, run) in self.all() {
            let run = run.lock().await;
            let run = run.as_ref().filter(|run| !run.is_over());

            waiting.extend(run.and_then(|run| run.news(&name)));
        }

        waiting
    }

    /// Has the run `name` go on alone, until it is dropped: it acts on a report that flow had no time to act on, sees each
    /// agent that ends, and tells its news, after what the maintainer knows from `told`.
    fn watch(
        &self,
        name: &str,
        run: &Shared<R>,
        mut at_work: watch::Receiver<Option<R::Session>>,
        mut told: Mark,
    ) {
        let (name, runner, run) = (name.to_owned(), self.runner.clone(), Arc::downgrade(run));
        let news = self.news.clone();

        tokio::spawn(async move {
            act(&name, &run, true).await;

            loop {
                let session = at_work.borrow_and_update().clone();

                tell(&name, &run, &mut told, &news).await;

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

    fn map_turns(&self) -> MutexGuard<'_, BTreeMap<String, Turns>> {
        self.turns.lock().unwrap_or_else(PoisonError::into_inner)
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

/// Where a run is: its status, and the length of its journal, as it may ask twice.
type Mark = (Status, usize);

fn mark<R: Runner>(run: &Run<R>) -> Mark {
    (run.status().clone(), run.entries().len())
}

/// Tells the news of the run `name` when it went on since `told`.
async fn tell<R: Runner>(
    name: &str,
    run: &Weak<AsyncMutex<Option<Run<R>>>>,
    told: &mut Mark,
    news: &UnboundedSender<News>,
) {
    let Some(run) = run.upgrade() else {
        return;
    };
    // Free only between two steps of the run: it is not seen halfway.
    let run = run.lock().await;
    let Some(run) = run.as_ref().filter(|run| mark(run) != *told) else {
        return;
    };

    *told = mark(run);

    if let Some(last) = run.news(name) {
        // With nobody to read it, flow stops.
        let _ = news.send(last);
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
