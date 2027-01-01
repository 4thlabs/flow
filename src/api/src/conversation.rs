//! The conversation of an agent, as the program of the agent keeps it: what the model writes, the tools it uses and
//! what they give, the files they change, the words it gets, and the end of each of its turns.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A conversation that the program of an agent keeps, under the id that flow gave it at its start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Conversation {
    /// The id under which the program keeps it, a UUID.
    pub id: String,
    /// The agent that holds it.
    pub agent: String,
    /// When its agent started, in UTC, RFC 3339, to the second, such as `2026-12-23T10:04:05Z`. A run that began it
    /// before flow kept the time has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub began: Option<String>,
    /// Whether the process of the agent still runs: the conversation may then grow.
    pub live: bool,
}

/// A part of a conversation, in order: what it holds from `first` to `next`. A place to read from, or before, is 0, or
/// a `first` or a `next` that flow gave, and nothing else. A part reads at most 256 KiB of the file that the program
/// keeps, and always one whole line of it at least, and never splits a line: a line that is still being written is read
/// in a later part, once it is whole.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct ConversationPart {
    /// What the part holds, in order.
    pub entries: Vec<ConversationEntry>,
    /// The place where the part begins, for what comes before it: the part that ends there. 0 when nothing is before
    /// it. A part may hold few entries, or none, while `first` is not 0, as the program keeps much that is not shown.
    pub first: u64,
    /// The place where the part ends, for what comes after it: the part that begins there.
    pub next: u64,
    /// Whether whole lines are there already after `next`: reading from it gives more at once.
    pub more: bool,
}

/// An entry of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConversationEntry {
    /// Its place in the conversation, unique and growing, for its order and to tell it from another one only: it is no
    /// place to read from or before, which is the `first` or the `next` of a part.
    pub place: u64,
    /// When the program wrote it, in UTC, RFC 3339, to the second, when the program says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// What it holds.
    #[serde(flatten)]
    pub what: ConversationEvent,
}

/// What an entry of a conversation holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConversationEvent {
    /// A text of the model, in Markdown.
    Text {
        /// The text.
        text: Piece,
    },
    /// A tool that the agent uses, any tool, known to flow or not.
    Tool {
        /// Its id in the conversation, which its result gives.
        id: String,
        /// Its name, such as `Bash` or `mcp__flow__task_report`.
        name: String,
        /// What it was given, as its JSON text, with its keys in the order that the program keeps.
        input: Piece,
    },
    /// What a tool gave back.
    Result {
        /// The id of the tool.
        tool: String,
        /// What it gave, as a text. What is not a text, such as an image, is named by its kind in brackets, such as
        /// `[image]`.
        text: Piece,
        /// Whether the tool failed.
        error: bool,
    },
    /// The change of a file that a tool made.
    Edit {
        /// The id of the tool.
        tool: String,
        /// The change.
        file: EditedFile,
    },
    /// Other files that a tool changed, of which the program keeps the path alone: it gives the change of a few files
    /// at most, when a command changes many. It comes after the changes that it gives, when there are others.
    MoreEdits {
        /// The id of the tool.
        tool: String,
        /// The path of each, as in an [`EditedFile`], 100 at most.
        paths: Vec<String>,
        /// How many more files the tool changed, that are not named in `paths`. Left out when there is none.
        #[serde(default, skip_serializing_if = "is_zero")]
        left_out: u64,
    },
    /// Words that the agent got.
    Words {
        /// The words.
        text: Piece,
        /// Who they are from.
        by: By,
    },
    /// The end of a turn of the agent: it waits for a message.
    End,
}

/// Who the words that an agent got are from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum By {
    /// The user, who sent them with `runs_say`.
    User,
    /// flow: a prompt, or a message of flow's own.
    Flow,
}

/// A text of a conversation, which holds 16 KiB at most: what is past it is cut, and counted.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Piece {
    /// The text, or its start when it was cut.
    pub text: String,
    /// How many bytes of the text were cut, after `text`. Left out when none was.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left_out: u64,
}

/// A file that a tool of an agent changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EditedFile {
    /// Its path, relative to the worktree when it is in it, else absolute.
    pub path: String,
    /// What became of it.
    pub change: Edited,
    /// How many lines the tool added.
    pub added: u32,
    /// How many lines the tool removed.
    pub removed: u32,
    /// The change as a unified diff, from a line `diff --git a/<path> b/<path>`, then `--- a/<path>`, or
    /// `--- /dev/null` for a new file, `+++ b/<path>`, or `+++ /dev/null` for a file removed, and its hunks, each from
    /// a line `@@ -a,b +c,d @@`. Left out past 64 KiB: `added` and `removed` still count.
    pub patch: Option<String>,
}

/// What a tool did to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Edited {
    /// It made it.
    Added,
    /// It removed it.
    Removed,
    /// It changed its content.
    Changed,
}

/// Whether a count is 0, for serde to leave it out.
fn is_zero(count: &u64) -> bool {
    *count == 0
}
