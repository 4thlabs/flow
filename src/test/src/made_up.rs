//! The reports that the tests make up, and the steps of a run.

use flow_api::{Entry, Outcome, Point, Report, Said, What};
use flow_core::Workflow;
use flow_core::journal::MAINTAINER;
use flow_core::workflow::{Facts, Memory};

use crate::Wrong;

/// The report of `task`, with `outcome`, the `HEAD` `head` and `points`, as an agent gives it.
pub fn report(task: &str, outcome: Outcome, head: u64, points: Vec<Point>) -> What {
    What::Report {
        report: Report {
            task: task.to_owned(),
            outcome,
            head: head.to_string(),
            summary: "x".to_owned(),
            points,
        },
        answers: None,
    }
}

/// The report `what` as the answer to a question of the agent `asker`.
pub fn answer(what: What, asker: &str) -> What {
    match what {
        What::Report { report, .. } => What::Report {
            report,
            answers: Some(asker.to_owned()),
        },
        what => what,
    }
}

/// A question of the agent of `task` to the task `to`.
pub fn question(task: &str, to: &str, head: u64) -> What {
    let keys = [
        ("text", Said::from("x")),
        ("options", Said::Texts(vec!["x".to_owned()])),
        ("to", to.into()),
    ];

    report(
        task,
        Outcome::NeedsAnswer,
        head,
        vec![Point::new("question", keys)],
    )
}

/// The maintainer speaks first.
pub fn words() -> What {
    What::Message {
        to: "dev".to_owned(),
        words: "x".to_owned(),
    }
}

/// What begins the summary of each made-up report, before the number of its entry and a period.
pub(crate) const MARKER: &str = "the summary of entry #";

/// Adds `what` to `journal`, from an agent when it is a report, else from the maintainer. A report takes the summary
/// that names its entry, such as `the summary of entry #12.`, so that a filled prompt shows which reports it gives.
pub fn push(journal: &mut Vec<Entry>, mut what: What) {
    let n = journal.len() as i64 + 1;
    let from = match &mut what {
        What::Report { report, .. } => {
            // The period ends the number: the marker of the entry 1 is not in the one of the entry 12.
            report.summary = format!("{MARKER}{n}.");
            "agent"
        }
        _ => MAINTAINER,
    };

    journal.push(Entry {
        n,
        from: from.to_owned(),
        at: None,
        what,
    });
}

/// The transition that `workflow` takes from `state`, with the memory of `journal`: its id, and where it goes.
///
/// # Errors
///
/// When a guard cannot be evaluated, or gives neither true nor false.
///
/// # Panics
///
/// When `workflow` has no state `state`, or `state` ends the run.
pub fn step(
    workflow: &Workflow,
    state: &str,
    journal: &[Entry],
    memory: &mut Memory,
) -> Result<(String, String), Wrong> {
    let next = workflow.next(&workflow.states[state], journal, memory);
    let next = next.map_err(|source| Wrong::Guard {
        state: state.to_owned(),
        source,
    })?;
    let taken = next.expect("a state with a task takes a line: its last one has no guard");

    Ok((taken.id.clone(), taken.to.clone()))
}

/// The facts of a made-up run, which a prompt reads.
pub fn run() -> Facts {
    Facts {
        repo: "4thlabs/flow".to_owned(),
        subject: "#12".to_owned(),
        brief: "#12".to_owned(),
        worktree: "/w/issue-12".to_owned(),
        branch: "issue-12".to_owned(),
        head: "abc".to_owned(),
        scratch: "/tmp/s".to_owned(),
        language: "French".to_owned(),
        stateless: true,
        earlier: Vec::new(),
    }
}
