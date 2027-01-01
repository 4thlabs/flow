//! Who does the tasks of a workflow.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;

/// An agent of a workflow: what flow starts to do a task.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    /// The program that runs it.
    pub cli: Cli,
    /// Its model, as its program names it.
    pub model: String,
    /// How much it thinks.
    pub effort: Effort,
    /// Whether each task has a new conversation. Else one conversation does all its tasks of a run, as long as it
    /// lasts.
    #[serde(default = "is_stateless")]
    pub stateless: bool,
    /// The files added to its system prompt, in order, from the folder of the workflow.
    #[serde(default)]
    pub system: Vec<String>,
}

/// An agent has a new conversation for each task, unless its workflow says otherwise.
fn is_stateless() -> bool {
    true
}

/// A program that runs an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cli {
    /// Claude Code.
    Claude,
}

/// How much an agent thinks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

/// What a state asks for with its `do`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// The file of its prompt, from the folder of the workflow. For a task with no agent, it is the text that flow
    /// publishes: its first line is the title, and the rest the description.
    pub prompt: String,
    /// The name of the agent that does it. `None` for a task that names a text for the forge in place of a prompt: flow
    /// publishes the work, and waits until it is merged.
    pub agent: Option<String>,
    /// What it is for, in a sentence, to a task that may ask it: flow tells it after the prompt of that task.
    pub about: Option<String>,
    /// The tasks that its agent may ask while it does it, each with the most times in one of its turns.
    pub asks: BTreeMap<String, u32>,
}

impl fmt::Display for Cli {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Claude => "claude",
        })
    }
}

impl fmt::Display for Effort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        })
    }
}
