//! Checks the reports that end a task.

use flow_api::{Outcome, Point, Report, Severity};
use flow_core::check;
use flow_core::journal::{Entry, What};

const HEAD: &str = "3e03c9e42718473aa607252aab95aa4533f4c428";

fn report(outcome: Outcome, points: Vec<Point>) -> Report {
    Report {
        task: "fix".to_owned(),
        outcome,
        head: HEAD.to_owned(),
        summary: "x".to_owned(),
        points,
    }
}

fn finding(id: &str, severity: Severity, again: Option<&str>) -> Point {
    Point::Finding {
        text: "x".to_owned(),
        id: id.to_owned(),
        severity,
        r#where: "a.rs:1".to_owned(),
        detail: None,
        root: None,
        again: again.map(str::to_owned),
    }
}

fn question() -> Point {
    Point::Question {
        text: "x".to_owned(),
        options: vec!["a".to_owned()],
        detail: None,
    }
}

/// The problems of `report`, for the task `fix`. The journal holds the high `H1` and the low `L1`, then the high `H2` in
/// a report that failed.
fn problems(report: &Report) -> String {
    let mut journal = Vec::new();

    for (outcome, points) in [
        (
            Outcome::Done,
            vec![
                finding("H1", Severity::High, None),
                finding("L1", Severity::Low, None),
            ],
        ),
        (Outcome::Failed, vec![finding("H2", Severity::High, None)]),
    ] {
        let report = self::report(outcome, points);

        journal.push(Entry {
            n: journal.len() as i64 + 1,
            from: "reviewer".to_owned(),
            what: What::Report { report },
        });
    }

    let checked = check(report, "fix", HEAD, &journal);

    checked.map_or_else(|refused| refused.to_string(), |()| String::new())
}

#[test]
fn a_right_report_is_taken() {
    for (outcome, points) in [
        (Outcome::Done, Vec::new()),
        (
            Outcome::Done,
            vec![finding("H3", Severity::High, Some("H1"))],
        ),
        // The same bug, still there.
        (
            Outcome::Done,
            vec![finding("H1", Severity::High, Some("H1"))],
        ),
        (Outcome::NeedsDecision, vec![question()]),
        (Outcome::Failed, Vec::new()),
    ] {
        assert_eq!(problems(&report(outcome, points.clone())), "", "{points:?}");
    }
}

#[test]
fn a_wrong_report_is_refused() {
    let no_finding =
        |id: &str| format!("again is {id:?}, which is no `high` finding of an earlier report");

    for (outcome, points, expected) in [
        (
            Outcome::NeedsDecision,
            Vec::new(),
            "outcome is \"needs_decision\", with no `question` point".to_owned(),
        ),
        (
            Outcome::Done,
            vec![question()],
            "a `question` point needs the outcome \"needs_decision\"".to_owned(),
        ),
        (
            Outcome::Done,
            vec![
                finding("F1", Severity::Low, None),
                finding("F1", Severity::High, None),
            ],
            "two findings have the id \"F1\"".to_owned(),
        ),
        (
            Outcome::Done,
            vec![finding("F1", Severity::Low, Some("H1"))],
            "the finding \"F1\" has `again`, and is not `high`".to_owned(),
        ),
        (
            Outcome::Done,
            vec![Point::Finding {
                text: "x".to_owned(),
                id: "F1".to_owned(),
                severity: Severity::Low,
                r#where: "a.rs:1".to_owned(),
                detail: None,
                root: Some("r".to_owned()),
                again: None,
            }],
            "the finding \"F1\" has `root`, and is not `high`".to_owned(),
        ),
        (
            Outcome::Done,
            vec![finding("F1", Severity::High, Some("nope"))],
            no_finding("nope"),
        ),
        (
            Outcome::Done,
            vec![finding("F1", Severity::High, Some("L1"))],
            no_finding("L1"),
        ),
        (
            Outcome::Done,
            vec![finding("F1", Severity::High, Some("H2"))],
            no_finding("H2"),
        ),
    ] {
        assert_eq!(
            problems(&report(outcome, points.clone())),
            expected,
            "{points:?}"
        );
    }
}

#[test]
fn an_id_of_an_earlier_finding_is_explained() {
    let kept = report(Outcome::Done, vec![finding("H1", Severity::High, None)]);

    assert_eq!(
        problems(&kept),
        "\"H1\" is an earlier `high` finding: for the same bug, set `again` to it, else give a new id"
    );
}

#[test]
fn every_problem_is_given() {
    let wrong = Report {
        task: "review".to_owned(),
        head: "abc".to_owned(),
        ..report(Outcome::Done, vec![question()])
    };

    assert_eq!(
        problems(&wrong),
        format!(
            "task is \"review\", not \"fix\"\n\
             head is \"abc\", but HEAD is {HEAD:?}\n\
             a `question` point needs the outcome \"needs_decision\""
        )
    );
}
