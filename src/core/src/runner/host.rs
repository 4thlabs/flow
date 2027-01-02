//! Where the program of an agent runs: the trait [`Host`], and [`Orca`], which runs it in one of its terminals.

mod orca;

use std::fmt;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{Command, RunnerError};

pub use orca::{Orca, Terminal};

/// Starts the program of an agent, talks to it and stops it. It does not know which program it is: a
/// [`Harness`](super::Harness) gives its command.
pub trait Host: Clone + Send + Sync + 'static {
    /// An agent that was started. flow keeps it on the disk, to find the agent again after a stop.
    type Session: Clone + fmt::Debug + Serialize + DeserializeOwned + Send + Sync + 'static;

    /// Starts an agent, and returns once it has begun its first prompt. Its files are no longer read then.
    ///
    /// flow keeps that a start is under way, with its conversation, until it returns. When flow stopped during it, or it
    /// gave no answer, flow has [`Host::find`] the agent that it may have left, and stops it before any new start, or
    /// any stop of the agents of the run: the agent must be found by its worktree and [`Launch::conversation`] alone.
    ///
    /// # Errors
    ///
    /// When the host cannot give it its command or its prompt, or the agent does not begin: it is then stopped. A
    /// [`RunnerError::Start`] says that the agent does not run. After another error, it may have started all the same.
    fn start(
        &self,
        launch: Launch<'_>,
    ) -> impl Future<Output = Result<Self::Session, RunnerError>> + Send;

    /// The agent that a [`Host::start`] of `conversation` in `worktree` left running, when that start was cut or gave no
    /// answer. `None` when none runs: a worktree that is gone has none. A host whose agents end with flow gives `None`
    /// once flow has started again.
    ///
    /// # Errors
    ///
    /// When the host cannot say.
    fn find(
        &self,
        worktree: &Path,
        conversation: &str,
    ) -> impl Future<Output = Result<Option<Self::Session>, RunnerError>> + Send;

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
    /// When the host cannot say.
    fn is_running(
        &self,
        session: &Self::Session,
    ) -> impl Future<Output = Result<bool, RunnerError>> + Send;

    /// Whether an agent that runs has ended its turn, and does nothing until a message comes. A command that it started may
    /// still wake it.
    ///
    /// # Errors
    ///
    /// When the host cannot say.
    fn is_at_rest(
        &self,
        session: &Self::Session,
    ) -> impl Future<Output = Result<bool, RunnerError>> + Send;

    /// Returns once an agent has ended, whatever ended it. It may take days, and can be dropped at any time.
    ///
    /// # Errors
    ///
    /// When the host can no longer tell.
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

/// A program to start for an agent.
#[derive(Debug, Clone, Copy)]
pub struct Launch<'a> {
    /// The title of the agent, for the user.
    pub title: &'a str,
    /// The name of its conversation, by which the host finds it again.
    pub conversation: &'a str,
    /// The folder it works in.
    pub worktree: &'a Path,
    /// What to run, whole but for the first prompt.
    pub command: &'a Command,
    /// The file of its first prompt, by its absolute path. The host adds its text to the command, as the
    /// last argument.
    pub prompt: &'a Path,
}
