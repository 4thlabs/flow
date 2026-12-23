//! The reports that the tests make up, and the steps of a run.

use flow_api::{Outcome, Point, Report, Said};
use flow_core::Workflow;
use flow_core::journal::{Entry, MAINTAINER, What};
use flow_core::workflow::{Facts, Memory};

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

pub fn push(journal: &mut Vec<Entry>, what: What) {
    let from = match what {
        What::Report { .. } => "agent",
        _ => MAINTAINER,
    };

    journal.push(Entry {
        n: journal.len() as i64 + 1,
        from: from.to_owned(),
        at: None,
        what,
    });
}

/// The transition that `workflow` takes from `state`, with the memory of `journal`: its id, and where it goes.
pub fn step(
    workflow: &Workflow,
    state: &str,
    journal: &[Entry],
    memory: &mut Memory,
) -> (String, String) {
    let next = workflow.next(&workflow.states[state], journal, memory);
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
