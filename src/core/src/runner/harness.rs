//! The program of an agent: the trait [`Harness`], and [`Claude`], which is Claude Code.

mod claude;

use std::ffi::OsString;
use std::fmt;
use std::path::Path;

use flow_api::ConversationPart;
use serde_json::Value;
use uuid::Uuid;

use super::{RunnerError, Start};
use crate::conversation::Reading;
use crate::turns::Turn;

pub use claude::Claude;

/// The program of an agent: how it is started, what it tells at the end of a turn, and the conversations that it
/// keeps. It does not know where it runs: a [`Host`](super::Host) does that.
pub trait Harness: fmt::Debug + Send + Sync + 'static {
    /// The command that runs the agent of `start`, whole but for its first prompt: the host adds the text of the prompt as
    /// the last argument. The agent tells flow the end of its turns, and gives its reports, under
    /// [`Start::conversation`].
    ///
    /// With [`Start::resume`], the agent goes on with the conversation that the program kept under [`Start::id`], and
    /// its first prompt is the next message of it. Else it begins a new conversation, kept under that id.
    fn command(&self, start: &Start<'_>) -> Command;

    /// How a turn ended, from what the program `told` flow then, in its own form.
    ///
    /// # Errors
    ///
    /// When `told` is not in that form.
    fn turn(&self, told: Value) -> Result<Turn, serde_json::Error>;

    /// What flow answers to the end of a turn, in the form of the program: `words` begin another turn, and with none the
    /// agent stops.
    fn answer(&self, words: Option<String>) -> Value;

    /// The conversation that the program of an agent in `worktree` keeps under `id`, the part that `reading` says.
    /// It can be read once the agent has ended too, and the engine follows it as it grows by reading it again from the
    /// `next` of the last part. A conversation that the program has not written yet is an empty part.
    ///
    /// It blocks: [`Runner::read`](super::Runner::read) calls it where it can.
    ///
    /// # Errors
    ///
    /// A [`RunnerError::Refused`] when the place of `reading` is none of the conversation: it is read again from 0, or
    /// from its last part. Another one when it cannot be read.
    fn read(
        &self,
        worktree: &Path,
        id: Uuid,
        reading: Reading,
    ) -> Result<ConversationPart, RunnerError>;
}

/// A program, and what it is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Its name in the `PATH`.
    pub program: &'static str,
    /// Its arguments, in order.
    pub args: Vec<OsString>,
}
