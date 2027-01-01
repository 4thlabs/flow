//! The entries of the journal of a run: the reports of its agents, the messages of the maintainer, and each conversation
//! of an agent that was lost, as flow keeps them, one on each line.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Outcome, Report};

/// An entry of the journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Entry {
    /// Its place in the journal, from 1. Signed, as CEL takes no number away from an unsigned one.
    pub n: i64,
    /// The agent it is from, or `maintainer`, or `flow` for the report of a task with no agent.
    pub from: String,
    /// The time flow wrote it, in UTC, RFC 3339, to the second, such as `2026-12-23T10:04:05Z`. An older journal has
    /// none. It is only shown: it is not in the memory of the run, and no guard reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// What it holds.
    #[serde(flatten)]
    pub what: What,
}

/// What an entry holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum What {
    /// The report of an agent.
    Report {
        /// The report, as the agent gave it, with the ids that flow gave to the points that left theirs out.
        report: Report,
        /// The agent whose question it answers, when its task was asked by another one: it is then no step of the
        /// run.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answers: Option<String>,
    },
    /// What the maintainer says to an agent that asked nothing.
    Message {
        /// The agent.
        to: String,
        /// The maintainer's words.
        words: String,
    },
    /// What the maintainer answers to the question of an agent.
    Answer {
        /// The agent that asked.
        answers: String,
        /// The maintainer's words.
        words: String,
    },
    /// The maintainer sends the run to a state, where it goes on with its task.
    Restart {
        /// The state.
        state: String,
        /// The maintainer's words, empty when they said none.
        words: String,
    },
    /// The agent lost its conversation, which its program could not take on again, such as when it no longer had it: a
    /// new one began, with the prompt of the task, then what waited for the agent.
    Lost {
        /// What the runner said, when the agent did not take the conversation on again.
        why: String,
    },
}

/// A part of the journal, as `task_journal` and `runs_journal` give it: the index, or whole entries. Each field that is
/// empty is left out.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct JournalPart {
    /// A line for each entry, in order, when neither `to` nor `points` is given.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub index: Vec<Line>,
    /// Whole entries, in order, when `to` or `points` is given.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<Entry>,
    /// The `n` to give as `from` for the rest, with the other arguments the same. Left out when nothing is left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<i64>,
}

/// The line of an entry, in the index of the journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Line {
    /// The place of the entry in the journal, from 1.
    pub n: i64,
    /// The agent it is from, or `maintainer`, or `flow` for the report of a task with no agent.
    pub from: String,
    /// The time flow wrote it, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// The task of a report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// How the task of a report ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    /// The first line of the summary of a report, of the maintainer's words, or of why a conversation was lost, cut
    /// with `…` past 200 characters.
    pub first: String,
}
