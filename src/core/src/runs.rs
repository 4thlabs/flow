//! Every run that flow knows, each in its folder.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::run::{Opening, Run, RunError, absolute, in_file, new_folder};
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

type Shared<R> = Arc<AsyncMutex<Run<R>>>;

/// A run that went wrong, by its name, and why.
pub type Failure = (String, RunError);

impl<R: Runner + Clone> Runs<R> {
    /// Opens each run of `folder`, which is created when it is not there, with the workflows of the folder `workflows`.
    /// A run that cannot be opened is left out, and given with the reason.
    ///
    /// # Errors
    ///
    /// When `folder` cannot be created or read.
    pub async fn open(
        runner: R,
        workflows: &Path,
        folder: &Path,
    ) -> Result<(Self, Vec<Failure>), RunError> {
        let (workflows, folder) = (absolute(workflows)?, absolute(folder)?);
        let mut runs = BTreeMap::new();
        let mut failures = Vec::new();

        for name in names(&folder).await.map_err(in_file(&folder))? {
            match Run::open(runner.clone(), &workflows, folder.join(&name)).await {
                Ok(run) => drop(runs.insert(name, Arc::new(AsyncMutex::new(run)))),
                Err(error) => failures.push((name, error)),
            }
        }

        let runs = Self {
            runner,
            workflows,
            folder,
            runs: Mutex::new(runs),
            starting: AsyncMutex::default(),
        };

        Ok((runs, failures))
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

            if run.is_over() {
                continue;
            }

            // A worktree that is gone is not this one.
            let other = tokio::fs::canonicalize(&run.opening().worktree).await;

            if other.is_ok_and(|other| other == real) {
                return Err(RunError::NotNow(format!(
                    "the run {name} is in this worktree already"
                )));
            }
        }

        let (name, folder) = new_folder(&self.folder, &name_of(&opening)).await?;
        let run = Run::start(
            self.runner.clone(),
            &self.workflows,
            folder.clone(),
            opening,
        )
        .await;
        let run = match run {
            Ok(run) => run,
            Err(error) => {
                // It is empty when nothing of the run was written. The error to tell is the first one.
                let _ = tokio::fs::remove_dir(&folder).await;

                return Err(error);
            }
        };

        self.map()
            .insert(name.clone(), Arc::new(AsyncMutex::new(run)));
        Ok(name)
    }

    /// The name of each run, in order.
    pub fn names(&self) -> Vec<String> {
        self.map().keys().cloned().collect()
    }

    /// The run `name`, for the caller alone until it drops it. It waits for who has it.
    pub async fn run(&self, name: &str) -> Option<OwnedMutexGuard<Run<R>>> {
        let run = Arc::clone(self.map().get(name)?);

        Some(run.lock_owned().await)
    }

    /// Acts on what happened with nobody to tell flow: a report that it had no time to act on, an agent that ended. A
    /// run that is busy waits for the next time. What went wrong is given.
    pub async fn watch(&self) -> Vec<Failure> {
        let mut failures = Vec::new();

        for (name, run) in self.all() {
            let Ok(mut run) = run.try_lock() else {
                continue;
            };
            let watched = match run.advance().await {
                Ok(()) => run.look().await,
                error => error,
            };

            failures.extend(watched.err().map(|error| (name, error)));
        }

        failures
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
            && tokio::fs::try_exists(entry.path().join(crate::run::KEPT)).await?
        {
            names.push(name);
        }
    }

    names.sort();
    Ok(names)
}
