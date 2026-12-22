//! Reads reports as the agents write them.

use flow_api::{Outcome, Report};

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
    assert_eq!(report.points[0].kind, "finding");
    // A new point, whose id flow gives, then one found again.
    assert_eq!(report.points[0].text("id"), None);
    assert_eq!(report.points[1].text("id"), Some("F1"));
    assert_eq!(report.points[1].text("detail"), None);
}

/// The keys of a point are the workflow's: the contract takes any, a text or a list of texts each.
#[test]
fn a_point_is_written_as_it_is_read() {
    for point in [
        r#"{"kind":"question","detail":"d","options":["a","b"],"text":"x"}"#,
        r#"{"kind":"question","options":[],"text":"x"}"#,
        r#"{"kind":"finding","id":"F1","severity":"low","text":"x","where":"a.rs:1"}"#,
        r#"{"kind":"anything"}"#,
    ] {
        let report = with(point).expect(point);
        let written = serde_json::to_string(&report.points[0]).expect(point);

        assert_eq!(written, point);
    }

    let question =
        with(r#"{"kind":"question","text":"x","options":["a","b"]}"#).expect("a question");

    assert_eq!(question.points[0].texts("options"), ["a", "b"]);
    assert_eq!(question.points[0].text("options"), None);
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
            r#"{"kind":"finding","id":3}"#,
            "expected a text or a list of texts",
        ),
        (
            r#"{"kind":"finding","ids":["a",3]}"#,
            "invalid type: integer `3`, expected a string",
        ),
        (
            r#"{"kind":"finding","about":{"a":"b"}}"#,
            "expected a text or a list of texts",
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

/// The tool is the same for every workflow: a point has `kind`, and any key of the workflow's.
#[test]
fn the_schema_of_a_point_takes_the_keys_of_any_workflow() {
    let schema = serde_json::to_value(schemars::schema_for!(Report)).expect("JSON");
    let point = &schema["$defs"]["Point"];

    assert_eq!(point["required"], serde_json::json!(["kind"]));
    assert_eq!(
        point["additionalProperties"],
        serde_json::json!({"$ref": "#/$defs/Said"})
    );
}
