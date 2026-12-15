//! The report that ends every task, the same for every workflow. Its docs go to the agents, with its JSON Schema.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What an agent reports at the end of its task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// The name of the task.
    pub task: String,
    /// How the task ended.
    pub outcome: Outcome,
    /// The full hash of the worktree's `HEAD` when the report is written, or `null` for a task that reads no branch.
    // Required, and `null` is a value of it: serde and schemars both take an `Option` for a key that can be left out.
    #[serde(deserialize_with = "Option::deserialize")]
    #[schemars(required, extend("type" = ["string", "null"]))]
    pub head: Option<String>,
    /// What was done or found, in plain sentences.
    pub summary: String,
    /// What the report tells, point by point: `[]` when there is none.
    pub points: Vec<Point>,
}

/// How a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The task is done.
    Done,
    /// What the task asks was already so, and nothing changed.
    NothingToDo,
    /// The agent cannot go on without the maintainer, and asks in its `question` points.
    NeedsDecision,
    /// The task cannot be done: the summary says why.
    Failed,
}

/// One thing that a report tells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Point {
    /// What only the maintainer can settle. Only in a report whose outcome is `needs_decision`.
    Question {
        /// The question, which stands on its own.
        text: String,
        /// The choices, the recommended one first.
        options: Vec<String>,
        /// Why it arises, and what each choice gives and costs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// Something to fix.
    Finding {
        /// What is wrong.
        text: String,
        /// Its name, unique in the report, and kept when the same one is found again.
        id: String,
        /// How much it weighs.
        severity: Severity,
        /// A file and its line, or what keeps a pull request from its merge.
        r#where: String,
        /// What shows it, and how to fix it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        /// The `id` of the earlier `high` finding of the same type. Only on a `high`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        again: Option<String>,
    },
    /// A finding that the task was sent, and fixed.
    Fixed {
        /// What was done.
        text: String,
        /// The `id` of the finding.
        id: String,
        /// Its test.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// What the issue or a finding says, what was done instead, and why.
    Departure {
        /// What was done instead.
        text: String,
        /// The `id` of the finding, when it is about one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// Why.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// Something seen outside the task, and left alone.
    FollowUp {
        /// What was seen.
        text: String,
        /// A file and its line.
        r#where: String,
        /// What shows it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// The answer to a review thread.
    Answer {
        /// The answer.
        text: String,
        /// The id of the thread.
        r#where: String,
        /// What shows it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
}

/// How much a finding weighs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// It must be fixed before the merge.
    High,
    /// It can be left.
    Low,
}
