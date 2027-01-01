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
    /// A short name for the run, never the instruction itself: one line of 40 characters at most, such as `#12` for an
    /// issue, `api#12` for an issue of another repository, or `fix-login` for an instruction. The run and its branch
    /// take their name from it, such as `flow-12`, and the news show it.
    pub subject: String,
    /// What the run is called in the lists, such as the title of its issue: one line of 100 characters at most. You give
    /// it: flow asks no forge for it. Leave it out when there is none: the lists then show the subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What the agents must do, as long as needed. Either an issue, which they read on the forge: `#12`, or
    /// `4thlabs/api#12` for one of another repository. Or an instruction, in the maintainer's words, when there is no
    /// issue. Or both: an issue, and what to do of it, such as the part that this repository takes when the issue
    /// spans several.
    pub brief: String,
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
    /// The short name of what it works on.
    pub subject: String,
    /// What it is called in the lists, such as the title of its issue, as who started it gave it. Left out when it has
    /// none: the lists then show the subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The state of the workflow where it is.
    pub state: String,
    /// What it does there.
    pub status: Status,
    /// Since when it is in its status, or, while it works, since it began the task of its state, in RFC 3339 to the
    /// second, such as `2026-12-23T10:04:05Z`: it starts again when its status changes, and when it enters a state. A
    /// task that an agent asks, and its answer, do not change it.
    pub since: String,
    /// The task that the agent of the state asked, while the run waits for its answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<String>,
}

/// What changed in the runs. It carries no state: the client reads again what changed, and reads everything once it
/// has lost the stream, as it may have missed a change meanwhile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    /// The run `name` changed: a report, its state, its status, words of the user, a run put in the queue, one
    /// that ended, or one that was cleaned. Or a ticket, a run not started yet, was written, changed, or no longer waits
    /// for the same runs. The client reads it again, with the tickets: when it is not found, it has left the list.
    Run {
        /// Its name.
        name: String,
    },
    /// The number of the runs that work at once changed.
    Parallel,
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
    /// It waits for a place: flow starts the first one as soon as there is one, the oldest when the user gave no order.
    Queued,
    /// An agent is at work on the task of the state.
    Working,
    /// The agent waits for the answer of the maintainer. Its questions are in the last report.
    Asking,
    /// Nothing goes on until the maintainer writes to its agent, when it is still there, restarts the task, or stops the
    /// run.
    Paused {
        /// What happened.
        why: String,
    },
    /// flow shared the work, and waits for its checks. No agent is at work.
    Waiting,
    /// The checks are green: the work waits for the user to merge it, and flow sees the merge on its own.
    Ready {
        /// Where the user reads the work, and merges it.
        link: String,
    },
    /// The run came to the end of its workflow.
    Ended,
    /// The maintainer stopped the run.
    Stopped,
}

impl Status {
    /// Whether the run takes one of the places of [`Parallel`]: it does while its agent is at work, and while it is
    /// paused, as it keeps its own. A run that asks, or whose work waits for its merge, takes none.
    #[must_use]
    pub fn takes_place(&self) -> bool {
        matches!(self, Self::Working | Self::Paused { .. })
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Queued => f.write_str("in the queue"),
            Self::Working => f.write_str("at work"),
            Self::Asking => f.write_str("waiting for an answer"),
            Self::Paused { why } => write!(f, "paused ({why})"),
            Self::Waiting => f.write_str("waiting for its checks"),
            Self::Ready { link } => write!(f, "ready to be merged: {link}"),
            Self::Ended => f.write_str("ended"),
            Self::Stopped => f.write_str("stopped"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_at_work_or_paused_takes_a_place() {
        let paused = Status::Paused {
            why: "a limit".to_owned(),
        };

        assert!(Status::Working.takes_place());
        assert!(paused.takes_place());

        for status in [
            Status::Queued,
            Status::Asking,
            Status::Waiting,
            Status::Ready {
                link: "https://example.com/1".to_owned(),
            },
            Status::Ended,
            Status::Stopped,
        ] {
            assert!(!status.takes_place(), "{status}");
        }
    }
}
