//! Checks the reports that end a task: the rules of flow, then the checks of the workflow.

use flow_api::{Outcome, Point, Report, Severity};
use flow_core::journal::{Entry, What};
use flow_core::{CheckError, Workflow, check};
use workflows::{TRANSLATION, parse};

#[path = "fixtures/workflows.rs"]
mod workflows;

const HEAD: &str = "3e03c9e42718473aa607252aab95aa4533f4c428";

/// A check of `TRANSLATION`: a `high` finding has a `detail`. It reads the report that comes, and those before it.
const WITH_CHECKS: &str = r#"
[check]
detailed = "report.points.filter(p, p.kind == 'finding' && p.severity == 'high' && !has(p.detail)).map(p, p.id + ' has no detail')"
new_id = "report.points.filter(p, p.kind == 'finding' && reports.exists(r, r.points.exists(q, q.id == p.id))).map(p, p.id + ' is taken')"
"#;

fn report(outcome: Outcome, points: Vec<Point>) -> Report {
    Report {
        task: "proofread".to_owned(),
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

/// The journal: the high `H1` and the low `L1`, then the high `H2` in a report that failed.
fn journal() -> Vec<Entry> {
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
            from: "writer".to_owned(),
            what: What::Report { report },
        });
    }

    journal
}

/// The problems of `report`, for the task `proofread` of `workflow`, after `journal()`.
fn problems_in(workflow: &Workflow, report: &Report) -> String {
    match check(report, "proofread", HEAD, &journal(), workflow) {
        Ok(()) => String::new(),
        Err(CheckError::Refused(refused)) => refused.to_string(),
        Err(CheckError::Value(error)) => panic!("{error}"),
    }
}

/// The problems of `report` for `TRANSLATION`, which has no check.
fn problems(report: &Report) -> String {
    problems_in(&parse(TRANSLATION), report)
}

#[test]
fn a_right_report_is_taken() {
    for (outcome, points) in [
        (Outcome::Done, Vec::new()),
        (Outcome::NeedsDecision, vec![question()]),
        (Outcome::Failed, Vec::new()),
    ] {
        assert_eq!(problems(&report(outcome, points.clone())), "", "{points:?}");
    }
}

/// `again`, `root` and the ids of earlier findings are the matter of the workflow.
#[test]
fn a_workflow_with_no_check_takes_any_finding() {
    let rooted = Point::Finding {
        text: "x".to_owned(),
        id: "L2".to_owned(),
        severity: Severity::Low,
        r#where: "a.rs:1".to_owned(),
        detail: None,
        root: Some("r".to_owned()),
        again: Some("nope".to_owned()),
    };

    for points in [
        vec![finding("H1", Severity::High, None)],
        vec![finding("F1", Severity::Low, Some("H1"))],
        vec![finding("F1", Severity::High, Some("nope"))],
        vec![rooted],
    ] {
        assert_eq!(
            problems(&report(Outcome::Done, points.clone())),
            "",
            "{points:?}"
        );
    }
}

#[test]
fn a_wrong_report_is_refused() {
    for (outcome, points, expected) in [
        (
            Outcome::NeedsDecision,
            Vec::new(),
            "outcome is \"needs_decision\", with no `question` point",
        ),
        (
            Outcome::Done,
            vec![question()],
            "a `question` point needs the outcome \"needs_decision\"",
        ),
        (
            Outcome::Done,
            vec![
                finding("F1", Severity::Low, None),
                finding("F1", Severity::High, None),
            ],
            "two findings have the id \"F1\"",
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
fn every_problem_is_given() {
    let wrong = Report {
        task: "review".to_owned(),
        head: "abc".to_owned(),
        ..report(Outcome::Done, vec![question()])
    };

    assert_eq!(
        problems(&wrong),
        format!(
            "task is \"review\", not \"proofread\"\n\
             head is \"abc\", but HEAD is {HEAD:?}\n\
             a `question` point needs the outcome \"needs_decision\""
        )
    );
}

/// `report` is the one that comes, and `reports` those before it: `H2` failed, and is in none.
#[test]
fn the_checks_of_the_workflow_refuse_a_report() {
    let workflow = parse(&format!("{TRANSLATION}{WITH_CHECKS}"));
    let detailed = Point::Finding {
        text: "x".to_owned(),
        id: "H3".to_owned(),
        severity: Severity::High,
        r#where: "a.rs:1".to_owned(),
        detail: Some("x".to_owned()),
        root: None,
        again: None,
    };

    for (outcome, points, expected) in [
        (Outcome::Done, vec![detailed.clone()], ""),
        (Outcome::Done, vec![finding("L2", Severity::Low, None)], ""),
        (Outcome::Done, vec![finding("H2", Severity::Low, None)], ""),
        (
            Outcome::NothingToDo,
            vec![finding("H3", Severity::High, None)],
            "H3 has no detail",
        ),
        // No guard reads a report that asks or fails: it is not checked, and the agent can always ask.
        (
            Outcome::NeedsDecision,
            vec![question(), finding("H3", Severity::High, None)],
            "",
        ),
        (
            Outcome::Failed,
            vec![finding("H3", Severity::High, None)],
            "",
        ),
        (
            Outcome::Done,
            vec![finding("L1", Severity::Low, None)],
            "L1 is taken",
        ),
        // With those of flow, in the order of the names of the checks.
        (
            Outcome::Done,
            vec![question(), finding("H1", Severity::High, None)],
            "a `question` point needs the outcome \"needs_decision\"\n\
             H1 has no detail\n\
             H1 is taken",
        ),
    ] {
        assert_eq!(
            problems_in(&workflow, &report(outcome, points.clone())),
            expected,
            "{points:?}"
        );
    }
}

#[test]
fn a_check_with_no_value_is_told() {
    let workflow = parse(&format!(
        "{TRANSLATION}\n[check]\nnumber = \"report.points.map(p, size(p.text))\"\n"
    ));
    let report = report(Outcome::Done, vec![finding("F1", Severity::Low, None)]);
    let checked = check(&report, "proofread", HEAD, &journal(), &workflow);

    let Err(CheckError::Value(error)) = checked else {
        panic!("{checked:?}");
    };

    assert_eq!(
        error.to_string(),
        "`report.points.map(p, size(p.text))` has no value: it gives no list of texts"
    );

    // What another check finds comes first, for the agent to mend it.
    let both = parse(&format!(
        "{TRANSLATION}\n[check]\na_bad = \"report.points.map(p, size(p.text))\"\n\
         detailed = \"report.points.filter(p, p.severity == 'high' && !has(p.detail)).map(p, p.id + ' has no detail')\"\n"
    ));
    let high = self::report(Outcome::Done, vec![finding("H3", Severity::High, None)]);

    assert_eq!(problems_in(&both, &high), "H3 has no detail");

    // So does what flow refuses.
    let wrong = Report {
        task: "review".to_owned(),
        ..report
    };

    assert_eq!(
        problems_in(&workflow, &wrong),
        "task is \"review\", not \"proofread\""
    );
}
