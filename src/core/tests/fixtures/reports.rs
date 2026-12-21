//! The reports that the tests make up, and the steps of a run.

use flow_api::{Outcome, Point, Report, Said};
use flow_core::Workflow;
use flow_core::journal::{Entry, MAINTAINER, What};
use flow_core::workflow::Facts;

/// A finding of `POINTS`, whose `severity` is `high` or `low`.
pub fn finding(id: &str, severity: &str, again: Option<&str>) -> Point {
    let keys = [
        ("text", Said::from("x")),
        ("id", id.into()),
        ("severity", severity.into()),
        ("where", "a.rs:1".into()),
    ];
    let mut point = Point::new("finding", keys);

    if let Some(again) = again {
        point.keys.insert("again".to_owned(), again.into());
    }

    point
}

pub fn report(task: &str, outcome: Outcome, head: u64, points: Vec<Point>) -> What {
    What::Report {
        report: Report {
            task: task.to_owned(),
            outcome,
            head: head.to_string(),
            summary: "x".to_owned(),
            points,
        },
    }
}

/// The maintainer speaks first.
pub fn words() -> What {
    What::Message {
        to: "dev".to_owned(),
        words: "x".to_owned(),
    }
}

pub fn push(journal: &mut Vec<Entry>, what: What) {
    let from = match what {
        What::Report { .. } => "agent",
        _ => MAINTAINER,
    };

    journal.push(Entry {
        n: journal.len() as i64 + 1,
        from: from.to_owned(),
        what,
    });
}

/// The transition that `workflow` takes from `state`: its id, and where it goes.
pub fn step(workflow: &Workflow, state: &str, journal: &[Entry]) -> (String, String) {
    let next = workflow.next(&workflow.states[state], journal);
    let next = next.unwrap_or_else(|error| panic!("{state}: {error}"));
    let taken = next.expect("the state does not end the run");

    (taken.id.clone(), taken.to.clone())
}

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
    }
}
