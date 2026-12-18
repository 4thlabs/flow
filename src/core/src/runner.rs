//! What runs the agents: the trait [`Runner`], and [`Orca`], which runs them in its terminals.

mod orca;

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::workflow::Agent;

pub use orca::{Orca, Terminal};

/// Starts agents, talks to them and stops them. The rest of flow knows no other way to reach one.
pub trait Runner: Clone + Send + Sync + 'static {
    /// An agent that was started. flow keeps it on the disk, to find the agent again after a stop.
    type Session: Clone + fmt::Debug + Serialize + DeserializeOwned + Send + Sync + 'static;

    /// Makes a worktree of the repository `repo`, such as `4thlabs/flow`, on the branch `branch` when the repository still
    /// has it, even when its work is in main through a rebase or a squash. Else it is on a new branch called `name`, or
    /// almost when there is one already, from the last state of the main branch.
    ///
    /// # Errors
    ///
    /// When the runner does not know the repository, or the worktree is not made.
    fn make_worktree(
        &self,
        repo: &str,
        name: &str,
        branch: Option<&str>,
    ) -> impl Future<Output = Result<PathBuf, RunnerError>> + Send;

    /// Removes a worktree that [`Runner::make_worktree`] made, and its branch when it is merged. No work is lost: a branch
    /// that is not merged stays, and so does a worktree with changes that are in no commit.
    ///
    /// # Errors
    ///
    /// When the worktree stays.
    fn remove_worktree(
        &self,
        worktree: &Path,
    ) -> impl Future<Output = Result<(), RunnerError>> + Send;

    /// Starts an agent, and returns once it has begun its first prompt. Its files are no longer read then.
    ///
    /// # Errors
    ///
    /// When one of its files is wrong, or the agent does not begin: it is then stopped. After a
    /// [`RunnerError::NoAnswer`], it may have started all the same.
    fn start(
        &self,
        start: Start<'_>,
    ) -> impl Future<Output = Result<Self::Session, RunnerError>> + Send;

    /// Sends `text` to an agent. One that works reads it without stopping.
    ///
    /// # Errors
    ///
    /// When the agent has ended, or the text did not reach it.
    fn send(
        &self,
        session: &Self::Session,
        text: &str,
    ) -> impl Future<Output = Result<(), RunnerError>> + Send;

    /// Whether an agent still runs, at work or not.
    ///
    /// # Errors
    ///
    /// When the runner cannot say.
    fn is_running(
        &self,
        session: &Self::Session,
    ) -> impl Future<Output = Result<bool, RunnerError>> + Send;

    /// Whether an agent that runs has ended its turn, and does nothing until a message comes. A command that it started may
    /// still wake it.
    ///
    /// # Errors
    ///
    /// When the runner cannot say.
    fn is_at_rest(
        &self,
        session: &Self::Session,
    ) -> impl Future<Output = Result<bool, RunnerError>> + Send;

    /// Returns once an agent has ended, whatever ended it. It may take days, and can be dropped at any time.
    ///
    /// # Errors
    ///
    /// When the runner can no longer tell.
    fn ended(
        &self,
        session: &Self::Session,
    ) -> impl Future<Output = Result<(), RunnerError>> + Send;

    /// Stops an agent, at work or not, and returns once it has ended. One that has ended already is stopped.
    ///
    /// # Errors
    ///
    /// When the agent may still run.
    fn stop(&self, session: &Self::Session)
    -> impl Future<Output = Result<(), RunnerError>> + Send;
}

/// An agent to start.
#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    /// The name of its run, which the agent gives to flow with its report.
    pub run: &'a str,
    /// Its title, for the maintainer.
    pub title: &'a str,
    /// The folder it works in.
    pub worktree: &'a Path,
    /// The name of this conversation, under which its program tells flow the end of its turns.
    pub conversation: &'a str,
    /// The agent, from the workflow.
    pub agent: &'a Agent,
    /// The file of what is added to its system prompt, by its absolute path.
    pub system: Option<&'a Path>,
    /// The file of its first prompt, by its absolute path.
    pub prompt: &'a Path,
}

/// Why a runner did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerError {
    /// It said no.
    Refused {
        /// Its name for the refusal, such as `terminal_handle_stale`.
        code: String,
        /// What it says of it.
        message: String,
    },
    /// It gave no answer that flow can read: what was asked may be done or not.
    NoAnswer(String),
    /// The agent did not start.
    Start(String),
}

impl fmt::Display for RunnerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { code, message } if code == message => {
                write!(f, "the runner refused: {code}")
            }
            Self::Refused { code, message } => write!(f, "the runner refused: {code}: {message}"),
            Self::NoAnswer(why) => f.write_str(why),
            Self::Start(why) => write!(f, "the agent did not start: {why}"),
        }
    }
}

impl Error for RunnerError {}
