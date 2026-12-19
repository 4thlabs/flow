//! The check of the report that ends a task.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use flow_api::{Outcome, Point, Report};

use crate::journal::Entry;
use crate::workflow::{EvalError, Workflow};

/// Why a report is refused: every problem, one or more, for the agent to mend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(Vec<String>);

/// Why a report is not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    /// The report is wrong, and the agent must mend it.
    Refused(Refused),
    /// A check of the workflow has no value: the workflow is wrong, not the report.
    Value(EvalError),
}

/// Checks what the form of `report` does not say: the rules of flow, then the checks of `workflow` on a report that a
/// guard reads, `done` or `nothing_to_do`. It ends the task
/// `task`, `head` is the `HEAD` of the worktree now, and `journal` has the entries before it.
///
/// # Errors
///
/// Every problem of the report, or else the check of the workflow that has no value.
pub fn check(
    report: &Report,
    task: &str,
    head: &str,
    journal: &[Entry],
    workflow: &Workflow,
) -> Result<(), CheckError> {
    let mut problems = Vec::new();

    if report.task != task {
        problems.push(format!("task is {:?}, not {task:?}", report.task));
    }

    if report.head != head {
        problems.push(format!("head is {:?}, but HEAD is {head:?}", report.head));
    }

    check_questions(report, &mut problems);
    check_ids(report, &mut problems);

    // Only a report that a guard reads: one that asks or fails reaches the maintainer as it is.
    let is_read = matches!(report.outcome, Outcome::Done | Outcome::NothingToDo);
    let (found, no_value) = match is_read {
        true => workflow.refusals(report, journal),
        false => (Vec::new(), None),
    };

    problems.extend(found);

    // A report that is wrong all the same is refused, for the agent to mend it: the check with no value is told once
    // nothing else is wrong.
    if let Some(error) = no_value
        && problems.is_empty()
    {
        return Err(CheckError::Value(error));
    }

    match problems.is_empty() {
        true => Ok(()),
        false => Err(CheckError::Refused(Refused(problems))),
    }
}

/// A question reaches the maintainer only by a report that waits for the answer.
fn check_questions(report: &Report, problems: &mut Vec<String>) {
    let asks = report.outcome == Outcome::NeedsDecision;
    let has_question = report
        .points
        .iter()
        .any(|point| matches!(point, Point::Question { .. }));

    if asks && !has_question {
        problems.push("outcome is \"needs_decision\", with no `question` point".to_owned());
    }

    if has_question && !asks {
        problems.push("a `question` point needs the outcome \"needs_decision\"".to_owned());
    }
}

/// A guard names a finding by its `id`: two in one report would be one.
fn check_ids(report: &Report, problems: &mut Vec<String>) {
    let mut ids = BTreeSet::new();

    for point in &report.points {
        if let Point::Finding { id, .. } = point
            && !ids.insert(id)
        {
            problems.push(format!("two findings have the id {id:?}"));
        }
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("\n"))
    }
}

impl Error for Refused {}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refused) => refused.fmt(f),
            Self::Value(error) => error.fmt(f),
        }
    }
}

impl Error for CheckError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Refused(refused) => Some(refused),
            Self::Value(error) => Some(error),
        }
    }
}
