//! A task sent to an agent, and the check of the report that ends it.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use flow_api::{Outcome, Point, Report, Severity};

use crate::journal::{Journal, is_finished};

/// A task sent to an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    /// The name of the task.
    pub task: String,
    /// The `id` of each finding that the task was sent.
    pub findings: Vec<String>,
}

/// Why a report is refused: every problem, one or more, for the agent to mend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(Vec<String>);

impl Assignment {
    /// Checks what the form of `report` does not say, where `head` is the `HEAD` of the worktree now, and `journal`
    /// the entries before the report.
    ///
    /// # Errors
    ///
    /// Every problem of the report.
    pub fn check(&self, report: &Report, head: &str, journal: &Journal) -> Result<(), Refused> {
        let mut problems = Vec::new();

        if report.task != self.task {
            problems.push(format!("task is {:?}, not {:?}", report.task, self.task));
        }

        if let Some(given) = &report.head
            && given != head
        {
            problems.push(format!("head is {given:?}, but HEAD is {head:?}"));
        }

        check_questions(report, &mut problems);
        check_findings(report, journal, &mut problems);
        self.check_sent(report, &mut problems);

        match problems.is_empty() {
            true => Ok(()),
            false => Err(Refused(problems)),
        }
    }

    /// Refuses a task that is over and says nothing of a finding it was sent.
    fn check_sent(&self, report: &Report, problems: &mut Vec<String>) {
        if !is_finished(report.outcome) {
            return;
        }

        for sent in &self.findings {
            let is_told = report.points.iter().any(|point| match point {
                Point::Fixed { id, .. } => id == sent,
                Point::Departure { id, .. } => id.as_ref() == Some(sent),
                _ => false,
            });

            if !is_told {
                problems.push(format!(
                    "the finding {sent:?} has no `fixed` or `departure` point"
                ));
            }
        }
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

fn check_findings(report: &Report, journal: &Journal, problems: &mut Vec<String>) {
    let mut ids = BTreeSet::new();

    for point in &report.points {
        let Point::Finding {
            id,
            severity,
            again,
            ..
        } = point
        else {
            continue;
        };

        if !ids.insert(id) {
            problems.push(format!("two findings have the id {id:?}"));
        }

        let Some(again) = again else {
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
fn was_high(name: &str, journal: &Journal) -> bool {
    let mut points = journal.reports().flat_map(|(_, report)| &report.points);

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
