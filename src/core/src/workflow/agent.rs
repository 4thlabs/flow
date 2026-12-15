//! Who does the tasks of a workflow.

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
    /// The files added to its system prompt, in order, from the folder of the workflow.
    #[serde(default)]
    pub system: Vec<String>,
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
    /// The file of its prompt, from the folder of the workflow.
    pub prompt: String,
    /// The name of the agent that does it.
    pub agent: String,
    /// Whether it goes on in one conversation, with the other tasks of this agent that have it. Else it has a new one.
    pub keep: bool,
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
