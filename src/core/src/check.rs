//! The check of the report that ends a task.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use flow_api::{Outcome, Point, Report, Severity};

use crate::journal::{Entry, reports};

/// Why a report is refused: every problem, one or more, for the agent to mend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(Vec<String>);

/// Checks what the form of `report` does not say. It ends the task `task`, `head` is the `HEAD` of the worktree now, and
/// `journal` has the entries before it.
///
/// # Errors
///
/// Every problem of the report.
pub fn check(report: &Report, task: &str, head: &str, journal: &[Entry]) -> Result<(), Refused> {
    let mut problems = Vec::new();

    if report.task != task {
        problems.push(format!("task is {:?}, not {task:?}", report.task));
    }

    if report.head != head {
        problems.push(format!("head is {:?}, but HEAD is {head:?}", report.head));
    }

    check_questions(report, &mut problems);
    check_findings(report, journal, &mut problems);

    match problems.is_empty() {
        true => Ok(()),
        false => Err(Refused(problems)),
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

fn check_findings(report: &Report, journal: &[Entry], problems: &mut Vec<String>) {
    let mut ids = BTreeSet::new();

    for point in &report.points {
        let Point::Finding {
            id,
            severity,
            root,
            again,
            ..
        } = point
        else {
            continue;
        };

        if !ids.insert(id) {
            problems.push(format!("two findings have the id {id:?}"));
        }

        if root.is_some() && *severity != Severity::High {
            problems.push(format!("the finding {id:?} has `root`, and is not `high`"));
        }

        let Some(again) = again else {
            if *severity == Severity::High && was_high(id, journal) {
                problems.push(format!(
                    "{id:?} is an earlier `high` finding: for the same bug, set `again` to it, else give a new id"
                ));
            }

            continue;
        };

        if *severity != Severity::High {
            problems.push(format!("the finding {id:?} has `again`, and is not `high`"));
        }

        if !was_high(again, journal) {
            problems.push(format!(
                "again is {again:?}, which is no `high` finding of an earlier report"
            ));
        }
    }
}

/// Whether `name` is the `id` of a `high` finding that a guard sees.
fn was_high(name: &str, journal: &[Entry]) -> bool {
    let mut points = reports(journal).flat_map(|(_, report)| &report.points);

    points.any(
        |point| matches!(point, Point::Finding { id, severity: Severity::High, .. } if id == name),
    )
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("\n"))
    }
}

impl Error for Refused {}
