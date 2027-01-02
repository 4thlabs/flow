//! [`OrcaWorktrees`], the source control of the runs whose agents are in Orca.

use std::path::{Path, PathBuf};
use std::time::Duration;

use flow_api::Changes;
use serde_json::Value;

use super::git::{fetch, without_passwords};
use super::{Git, SourceControl, SourceError, UpToDate};
use crate::changes::ChangesError;
use crate::orca::{Program, flag, in_worktree, is_worktree_gone, text, value};
use crate::runner::RunnerError;

/// The longest that Orca takes to make a worktree: one that comes later is there, and flow does not know it.
const CREATE: Duration = Duration::from_secs(5 * 60);

/// Orca makes the worktrees and removes them, so that it shows them as its own, and [`Git`] does the rest. The clone of a
/// repository is the one that Orca has.
#[derive(Debug, Clone)]
pub struct OrcaWorktrees {
    program: Program,
    git: Git,
}

impl OrcaWorktrees {
    /// Calls `program`: `orca`, or its path.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: Program(program.into()),
            git: Git::default(),
        }
    }
}

impl SourceControl for OrcaWorktrees {
    async fn make_worktree(&self, repo: &str, name: &str) -> Result<PathBuf, SourceError> {
        let listed = self.program.call(["project", "setups"], &[]).await?;
        let setups: Vec<&Value> = value(&listed, "/setups", Value::as_array)?
            .iter()
            .filter(|setup| is_of(setup, repo))
            .collect();
        let [setup] = setups[..] else {
            let count = setups.len();

            return Err(SourceError::Refused(format!(
                "Orca has {count} repositories {repo} on this machine, and flow needs one"
            )));
        };

        // Orca starts from what the repository knew of its main branch, which may be old.
        fetch(Path::new(&text(setup, "/path")?)).await?;

        let args = [
            flag("--repo=id:", text(setup, "/repoId")?),
            flag("--name=", name),
            flag("--branch=", name),
            "--no-parent".into(),
        ];
        let made = self
            .program
            .call_for(CREATE, ["worktree", "create"], &args)
            .await?;

        Ok(text(&made, "/worktree/path")?.into())
    }

    async fn remove_worktree(&self, worktree: &Path) -> Result<(), SourceError> {
        // Orca removes the branch when it is in what the repository knows of main. One that stays is no failure.
        if let Err(why) = fetch(worktree).await {
            tracing::warn!("{why}");
        }

        let args = [in_worktree(worktree), "--delete-branch".into()];

        match self.program.call(["worktree", "rm"], &args).await {
            Err(error) if is_worktree_gone(&error, worktree) => Ok(()),
            result => Ok(result.map(drop)?),
        }
    }

    async fn changes(&self, worktree: &Path) -> Result<Changes, ChangesError> {
        self.git.changes(worktree).await
    }

    async fn bring_up_to_date(&self, worktree: &Path) -> Result<UpToDate, SourceError> {
        self.git.bring_up_to_date(worktree).await
    }
}

impl From<RunnerError> for SourceError {
    fn from(error: RunnerError) -> Self {
        // Orca may repeat what git said.
        let why = without_passwords(&error.to_string());

        match error {
            RunnerError::Refused { .. } => Self::Refused(why),
            RunnerError::NoAnswer(_) | RunnerError::Start(_) => Self::NoAnswer(why),
        }
    }
}

/// Whether `setup`, a project of Orca, is the repository `repo` on this machine. Its id is `github:4thlabs/flow`, or
/// `git:forge.example.com/4thlabs/flow` for another forge.
fn is_of(setup: &Value, repo: &str) -> bool {
    let read = |key: &str| setup.get(key).and_then(Value::as_str).unwrap_or_default();
    let id = read("projectId").to_ascii_lowercase();
    let repo = repo.to_ascii_lowercase();

    read("hostId") == "local"
        && id
            .strip_suffix(&repo)
            .is_some_and(|start| start.ends_with([':', '/']))
}
