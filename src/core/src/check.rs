//! The check of the report that ends a task.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use flow_api::{Outcome, Report};

use crate::journal::{Entry, is_finished, times_asked};
use crate::workflow::{EvalError, Given, Memory, QUESTION, TO, Workflow};

/// Why a report is refused: every problem, one or more, for the agent to mend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(Vec<String>);

/// A report that flow takes, with the ids that it gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// The report, with the id of each point that left it out, as flow keeps it.
    pub report: Report,
    /// The ids that flow gave, in the order of the points.
    pub given: Vec<Given>,
}

/// Why a report is not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    /// The report is wrong, and the agent must mend it.
    Refused(Refused),
    /// A rule of the workflow has no value: the workflow is wrong, not the report.
    Value(EvalError),
}

/// Checks what the form of `report` does not say: the rules of flow and its points against the kinds of `workflow`,
/// then, when a guard reads it, `done` or `nothing_to_do`, their ids, which flow gives to those that leave them out,
/// and the rules of those kinds on the report with its ids. It ends the task `task`, `head`
/// is the `HEAD` of the worktree now, and `journal` has the entries before it. `memory` follows `journal`: a [`Memory`]
/// follows one journal of one workflow, and a shorter journal makes it start again.
///
/// # Errors
///
/// Every problem of the report, or else the rule of the workflow that has no value.
pub fn check(
    report: &Report,
    task: &str,
    head: &str,
    journal: &[Entry],
    memory: &mut Memory,
    workflow: &Workflow,
) -> Result<Checked, CheckError> {
    let mut problems = Vec::new();

    if report.task != task {
        problems.push(format!("task is {:?}, not {task:?}", report.task));
    }

    if report.head != head {
        problems.push(format!("head is {:?}, but HEAD is {head:?}", report.head));
    }

    check_questions(report, &mut problems);
    check_addressee(report, task, journal, workflow, &mut problems);
    problems.extend(workflow.points.problems(&report.points));

    // The problems name each point as the agent wrote it, and the rules read it with its ids.
    let written = report;
    let mut report = written.clone();
    let (given, unknown) = workflow.points.give_ids(&mut report, journal);

    problems.extend(unknown);
    problems.extend(workflow.points.check_refs(written, journal));

    // Only a report that a guard reads: one that asks or fails reaches the maintainer as it is.
    let is_read = is_finished(report.outcome);
    let (found, no_value) = match is_read {
        true => workflow.refusals(&report, &written.points, journal, memory),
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
        true => Ok(Checked { report, given }),
        false => Err(CheckError::Refused(Refused(problems))),
    }
}

/// A question reaches the maintainer or another task only by a report that waits for the answer.
fn check_questions(report: &Report, problems: &mut Vec<String>) {
    let has_question = report.points.iter().any(|point| point.kind == QUESTION);
    let outcome = match report.outcome {
        Outcome::NeedsDecision => "needs_decision",
        Outcome::NeedsAnswer => "needs_answer",
        _ if has_question => {
            problems.push(
                "a `question` point needs the outcome \"needs_decision\" or \"needs_answer\""
                    .to_owned(),
            );
            return;
        }
        _ => return,
    };

    if !has_question {
        problems.push(format!(
            "outcome is \"{outcome}\", with no `question` point"
        ));
    }
}

/// A question goes to the maintainer, with no `to`, or to one task that the task of the report may ask, all of them
/// with its `to`, as many times as it says in one of its turns.
fn check_addressee(
    report: &Report,
    task: &str,
    journal: &[Entry],
    workflow: &Workflow,
    problems: &mut Vec<String>,
) {
    let questions = report.points.iter().filter(|point| point.kind == QUESTION);
    let addressees: BTreeSet<Option<&str>> = questions.map(|point| point.text(TO)).collect();

    if report.outcome == Outcome::NeedsDecision {
        if addressees.iter().any(Option::is_some) {
            problems.push(
                "a question to the maintainer has no `to`: the outcome \"needs_answer\" asks another task"
                    .to_owned(),
            );
        }

        return;
    }

    if report.outcome != Outcome::NeedsAnswer {
        return;
    }

    if addressees.contains(&None) {
        problems.push(
            "each question of a report \"needs_answer\" names with `to` the task that answers it"
                .to_owned(),
        );
        return;
    }

    let to = match Vec::from_iter(addressees.into_iter().flatten()).as_slice() {
        [] => return,
        [to] => *to,
        _ => {
            problems
                .push("the questions of a report \"needs_answer\" are all for one task".to_owned());
            return;
        }
    };
    let asks = workflow.tasks.get(task).map(|task| &task.asks);

    let Some(&most) = asks.and_then(|asks| asks.get(to)) else {
        let may: Vec<&str> = asks
            .into_iter()
            .flatten()
            .map(|(to, _)| to.as_str())
            .collect();
        let may = match may.as_slice() {
            [] => "no task: ask the maintainer, with the outcome \"needs_decision\"".to_owned(),
            may => may.join(", "),
        };

        problems.push(format!("{task} cannot ask {to:?}: it may ask {may}"));
        return;
    };

    if times_asked(journal, to) >= most {
        problems.push(format!(
            "{task} has asked {to} {most} times in this turn, which is the most: go on with what you have, or ask \
             the maintainer, with the outcome \"needs_decision\""
        ));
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
