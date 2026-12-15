//! Reads reports as the agents write them.

use flow_api::{Outcome, Point, Report, Severity};

const NOTE: &str = include_str!("../../../docs/workflow-format.md");

/// The example of the section "The report" of the note.
fn example() -> &'static str {
    let (_, rest) = NOTE
        .split_once("## The report\n")
        .expect("the note has the section");
    let (_, rest) = rest.split_once("```json\n").expect("it has an example");
    let (example, _) = rest.split_once("```").expect("the example ends");

    example
}

/// A report with one point.
fn with(point: &str) -> serde_json::Result<Report> {
    serde_json::from_str(&format!(
        r#"{{"task": "t", "outcome": "done", "head": "abc", "summary": "s", "points": [{point}]}}"#
    ))
}

#[test]
fn the_example_of_the_note_is_read() {
    let report: Report = serde_json::from_str(example()).expect("a report");

    assert_eq!(report.outcome, Outcome::Done);
    assert!(matches!(
        &report.points[0],
        Point::Finding { id, severity: Severity::High, again: Some(again), .. }
            if id == "F3" && again == "F1"
    ));
    assert!(matches!(&report.points[1], Point::FollowUp { .. }));
}

#[test]
fn every_kind_of_point_is_written_as_it_is_read() {
    for point in [
        r#"{"kind":"question","text":"x","options":["a","b"],"detail":"d"}"#,
        r#"{"kind":"question","text":"x","options":[]}"#,
        r#"{"kind":"finding","text":"x","id":"F1","severity":"low","where":"a.rs:1"}"#,
        r#"{"kind":"fixed","text":"x","id":"F1"}"#,
        r#"{"kind":"departure","text":"x"}"#,
        r#"{"kind":"departure","text":"x","id":"F1","detail":"d"}"#,
        r#"{"kind":"follow_up","text":"x","where":"a.rs:1"}"#,
        r#"{"kind":"answer","text":"x","where":"thread 1"}"#,
    ] {
        let report = with(point).expect(point);
        let written = serde_json::to_string(&report.points[0]).expect(point);

        assert_eq!(written, point);
    }
}

/// `has(p.again)` is true for a `null` in CEL: one must never reach the journal.
#[test]
fn a_null_is_written_as_a_key_left_out() {
    let point =
        r#"{"kind":"finding","text":"x","id":"F1","severity":"high","where":"a","again":null}"#;
    let report = with(point).expect("a null is a key left out");
    let written = serde_json::to_string(&report).expect("it is written");

    assert!(!written.contains("again"), "{written}");
}

#[test]
fn a_wrong_form_is_refused() {
    for (point, expected) in [
        (r#"{"text":"x"}"#, "missing field `kind`"),
        (
            r#"{"kind":"fnding","text":"x"}"#,
            "unknown variant `fnding`",
        ),
        (r#"{"kind":"fixed","text":"x"}"#, "missing field `id`"),
        (
            r#"{"kind":"fixed","text":"x","id":"F1","severity":"low"}"#,
            "unknown field `severity`",
        ),
        (
            r#"{"kind":"finding","text":"x","id":"F1","severity":"medium","where":"a"}"#,
            "unknown variant `medium`",
        ),
        (
            r#"{"kind":"finding","text":"x","id":"F1","severity":"high","where":"a","family":"f"}"#,
            "unknown field `family`",
        ),
    ] {
        let error = with(point).expect_err(point).to_string();

        assert!(error.contains(expected), "{point}: {error}");
    }
}

#[test]
fn every_key_of_the_envelope_is_required() {
    for key in ["task", "outcome", "head", "summary", "points"] {
        let mut report: serde_json::Value = serde_json::from_str(example()).expect("JSON");

        report.as_object_mut().expect("an object").remove(key);

        let error = serde_json::from_value::<Report>(report).expect_err(key);

        assert_eq!(error.to_string(), format!("missing field `{key}`"));
    }
}

/// Two reports with no head would be at the same one, and a guard would see no change of the code.
#[test]
fn a_null_head_is_refused() {
    let report = example().replace("\"3e03c9e42718473aa607252aab95aa4533f4c428\"", "null");
    let error = serde_json::from_str::<Report>(&report).expect_err("no head");

    assert!(
        error.to_string().starts_with("invalid type: null"),
        "{error}"
    );
}

#[test]
fn the_schema_says_what_is_required() {
    let schema = schemars::schema_for!(Report);

    assert_eq!(
        schema.get("required"),
        Some(&serde_json::json!([
            "task", "outcome", "head", "summary", "points"
        ]))
    );
}
