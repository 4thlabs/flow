//! What runs the agents: the trait [`Runner`], [`Orca`], which runs them in its terminals, [`Process`], which runs them
//! as processes of flow, [`Pair`], which has two runners as one, how a conversation names itself in the calls of its
//! agent, and how the file that Claude Code keeps of it is read.

mod dialect;
mod orca;
mod pair;
mod process;
mod transcript;

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use flow_api::ConversationPart;
use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::conversation::Reading;
use crate::workflow::Agent;

pub use orca::{Orca, Terminal};
pub use pair::{Pair, Paired, Side};
pub use process::{Options, Process, Spawned};

/// Starts agents, talks to them and stops them. The rest of flow knows no other way to reach one.
pub trait Runner: Clone + Send + Sync + 'static {
    /// An agent that was started. flow keeps it on the disk, to find the agent again after a stop.
    type Session: Clone + fmt::Debug + Serialize + DeserializeOwned + Send + Sync + 'static;

    /// Makes a worktree of the repository `repo`, such as `4thlabs/flow`, from the last state of its main branch. It is on a
    /// new branch called `name`, or almost when there is one already.
    ///
    /// # Errors
    ///
    /// When the runner does not know the repository, or the worktree is not made.
    fn make_worktree(
        &self,
        repo: &str,
        name: &str,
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
    /// With [`Start::resume`], the agent goes on with the conversation that its program kept under [`Start::id`], and
    /// its first prompt is the next message of it. Else it begins a new conversation, kept under that id.
    ///
    /// flow keeps that a start is under way, with its conversation, until it returns. When flow stopped during it, or it
    /// gave no answer, flow has [`Runner::find`] the agent that it may have left, and stops it before any new start, or
    /// any stop of the agents of the run: the agent must be found by its worktree and [`Start::conversation`] alone.
    ///
    /// # Errors
    ///
    /// When one of its files is wrong, or the agent does not begin: it is then stopped. A [`RunnerError::Start`] says
    /// that the agent does not run. After another error, it may have started all the same.
    fn start(
        &self,
        start: Start<'_>,
    ) -> impl Future<Output = Result<Self::Session, RunnerError>> + Send;

    /// The agent that a [`Runner::start`] of `conversation` in `worktree` left running, when that start was cut or gave no
    /// answer. `None` when none runs: a worktree that is gone has none. A runner whose agents end with flow gives `None`
    /// once flow has started again.
    ///
    /// # Errors
    ///
    /// When the runner cannot say.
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

    /// The conversation that the program of an agent in `worktree` keeps under `id`, the part that `reading` says.
    /// It can be read once the agent has ended too, and the engine follows it as it grows by reading it again from the
    /// `next` of the last part. A conversation that the program has not written yet is an empty part.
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
    ) -> impl Future<Output = Result<ConversationPart, RunnerError>> + Send;
    /// The name of the runner that starts the agents of a new run, which the run keeps. `None` for a runner that has no
    /// name, as when flow has one runner only.
    fn kind(&self) -> Option<&str> {
        None
    }

    /// This runner, bound to the runner called `kind`, which a run kept: the one that started its agents, whatever the
    /// runner of new runs is now. `None` is a run kept with no name, before flow had more than one runner.
    ///
    /// # Errors
    ///
    /// A [`RunnerError::Refused`] when it has no runner of that name.
    fn of_kind(&self, kind: Option<&str>) -> Result<Self, RunnerError> {
        match kind {
            Some(kind) if Some(kind) != self.kind() => Err(RunnerError::unknown(kind)),
            _ => Ok(self.clone()),
        }
    }

    /// Whether the agent ends when flow stops. flow then takes it on again at its next start, with a first message
    /// that says that its turn was cut.
    fn ends_with_flow(&self, session: &Self::Session) -> bool {
        let _ = session;

        false
    }

    /// What the runner knows of why an agent that has ended has ended, such as its exit status and the end of what it
    /// wrote on its errors, for the user. It holds no secret: the runner removes them. `None` when it knows nothing.
    fn why_ended(&self, session: &Self::Session) -> impl Future<Output = Option<String>> + Send {
        let _ = session;

        async { None }
    }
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
    /// The name of this conversation, under which its program tells flow the end of its turns, and gives its reports.
    pub conversation: &'a str,
    /// The id of this conversation, under which its program keeps it on the disk. flow gives it, not the runner.
    pub id: Uuid,
    /// Whether the agent goes on with the conversation kept under `id`, rather than starting a new one.
    pub resume: bool,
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
    /// The agent did not start, and does not run: one that may still be there is a [`RunnerError::NoAnswer`].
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

impl RunnerError {
    /// The refusal of a runner called `kind` that is not there.
    pub(crate) fn unknown(kind: &str) -> Self {
        Self::Refused {
            code: "unknown_runner".to_owned(),
            message: format!("flow has no runner called {kind:?}"),
        }
    }
}

/// The name of a conversation as the value of the header [`CONVERSATION`](flow_api::CONVERSATION), and as one part of the path of a URL: an ASCII letter, a
/// digit, `-` and `_` stay, and every other byte of its UTF-8 is `%` and two hexadecimal digits. A header may hold no
/// other character, and a name holds those of its task.
pub fn encode_conversation(name: &str) -> String {
    let encoded = name.bytes().map(|byte| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    });

    encoded.collect()
}

/// The name of a conversation from what [`encode_conversation`] gives, or `None` when `value` is not such a text: a
/// character that is not kept as it is, a `%` with no two hexadecimal digits, or bytes that are not UTF-8.
pub fn decode_conversation(value: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(value.len());
    let mut rest = value.as_bytes();

    while let [first, after @ ..] = rest {
        let (byte, next) = match (first, after) {
            (b'%', [high, low, next @ ..]) => ((digit(*high)? << 4) | digit(*low)?, next),
            (b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_', _) => (*first, after),
            _ => return None,
        };

        bytes.push(byte);
        rest = next;
    }

    String::from_utf8(bytes).ok()
}

/// The value of a hexadecimal digit, in either case. `u8::from_str_radix` would take a sign too.
fn digit(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|digit| u8::try_from(digit).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_comes_back_as_it_was() {
        for name in ["1-write", "2-révision", "3-校对", "4-a%b", "5-a_b-c", ""] {
            let encoded = encode_conversation(name);

            assert!(encoded.is_ascii(), "{encoded}");
            assert_eq!(decode_conversation(&encoded).as_deref(), Some(name));
        }

        assert_eq!(encode_conversation("2-révision"), "2-r%C3%A9vision");
        assert_eq!(encode_conversation("4-a%b"), "4-a%25b");
    }

    #[test]
    fn a_value_that_no_name_gives_is_refused() {
        for value in [
            "1 write", "1-a%", "1-a%2", "1-a%zz", "1-a%+1", "1-%FF", "1-é",
        ] {
            assert_eq!(decode_conversation(value), None, "{value}");
        }
    }
}
