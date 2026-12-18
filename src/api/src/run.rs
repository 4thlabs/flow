//! What the maintainer starts and sees of a run.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Report;

/// A run to start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewRun {
    /// The name of the workflow, as `workflows_list` gives it.
    pub workflow: String,
    /// The repository, as the forge names it, such as `4thlabs/flow`.
    pub repo: String,
    /// What the run works on, such as the number of an issue.
    pub subject: String,
    /// Left out: flow makes a worktree on a new branch, from the last state of main, and removes it at the end. Else the
    /// absolute path of one that Orca knows, for this run only, on its own branch.
    pub worktree: Option<String>,
}

/// A run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Run {
    /// Its name, which the other tools take.
    pub name: String,
    /// The name of its workflow.
    pub workflow: String,
    /// The repository.
    pub repo: String,
    /// What it works on.
    pub subject: String,
    /// The state of the workflow where it is.
    pub state: String,
    /// What it does there.
    pub status: Status,
}

/// A run, with what its agents said last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunDetail {
    /// The run.
    pub run: Run,
    /// The last report of an agent. When the run asks, it holds the questions.
    pub last_report: Option<Report>,
    /// The folder where its agents work, while it is there.
    pub worktree: Option<String>,
    /// The folder of its journal, `journal.jsonl`, and of the prompts that its agents got.
    pub folder: String,
}

/// How many runs have their agent at work at once. A run that asks takes no place, and one that
/// is paused keeps its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Parallel {
    /// The number now.
    pub count: u32,
    /// The one of the settings.
    pub default: u32,
}

/// What a run does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// It waits for a place: flow starts the oldest one as soon as there is one.
    Queued,
    /// An agent is at work on the task of the state.
    Working,
    /// The agent waits for the answer of the maintainer. Its questions are in the last report.
    Asking,
    /// It is at a state that waits for the maintainer, with no agent, and holds no place: `runs_restart` with a state of
    /// its workflow sends it on. Its worktree stays.
    Waiting,
    /// Nothing goes on until the maintainer writes to its agent, when it is still there, restarts the task, or stops the
    /// run.
    Paused {
        /// What happened.
        why: String,
    },
    /// The run came to the end of its workflow.
    Ended,
    /// The maintainer stopped the run.
    Stopped,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Queued => f.write_str("in the queue"),
            Self::Working => f.write_str("at work"),
            Self::Asking => f.write_str("waiting for an answer"),
            Self::Waiting => f.write_str("waiting for the maintainer"),
            Self::Paused { why } => write!(f, "paused ({why})"),
            Self::Ended => f.write_str("ended"),
            Self::Stopped => f.write_str("stopped"),
        }
    }
}
