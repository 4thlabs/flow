//! [`Dialect`]: what the process runner knows of the program of an agent, chosen by its `cli`: its command line, how a
//! message is written to it, and what its lines say.

pub(crate) mod claude;

use std::ffi::OsString;

use super::{RunnerError, Start};
use crate::workflow::Cli;

/// The program of an agent, as the process runner speaks to it: one line of JSON for each message on its input, and one
/// for each event on its output.
pub(crate) trait Dialect: Send + Sync {
    /// The program to start for `start`, and its arguments. Its tools of flow are at the URL `tools`, and it tells the
    /// end of its turns at the URL `turns`, followed by `/` and the name of the conversation.
    ///
    /// # Errors
    ///
    /// When a file or a value of `start` cannot be given to the program.
    fn command(
        &self,
        start: &Start<'_>,
        tools: &str,
        turns: &str,
    ) -> Result<(OsString, Vec<OsString>), RunnerError>;

    /// A message of the user, as one line, with its end.
    fn message(&self, text: &str) -> String;

    /// What a line of its output says.
    fn read(&self, line: &[u8]) -> Event;

    /// Whether `errors`, the end of what it wrote on its errors, says that it has no conversation of the id that it was
    /// told to go on with.
    fn has_no_conversation(&self, errors: &str) -> bool;
}

/// What a line of the output of an agent says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    /// It has begun its conversation.
    Started {
        /// The MCP servers that did not start, by name, with what the program says of each.
        failed: Vec<(String, String)>,
        /// Where its key to the API comes from, as the program names it.
        key: Option<String>,
    },
    /// Its turn ended, with what went wrong when it failed, such as a limit of use that is reached.
    TurnEnded(Option<String>),
    /// Something went wrong, and the program may try again, such as a call of the API.
    Failed(String),
    /// It has no conversation of the id that it was told to go on with, and ends, with what it says.
    NoConversation(String),
    /// Anything else: its messages, its tools and their results.
    Other,
}

/// The dialect of the program `cli`.
pub(crate) fn of(cli: Cli) -> &'static dyn Dialect {
    match cli {
        Cli::Claude => &claude::Claude,
    }
}
