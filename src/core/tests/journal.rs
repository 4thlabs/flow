//! Writes a journal, and reads it again.

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use flow_api::{Outcome, Point, Report, Said};
use flow_core::Journal;
use flow_core::journal::{MAINTAINER, What, read, reports, with_points};
use tempfile::TempDir;

/// A new folder, removed at the end of the test, and the path of a journal in it.
fn folder() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("journal.jsonl");

    (folder, path)
}

fn report(task: &str, outcome: Outcome) -> What {
    What::Report {
        report: Report {
            task: task.to_owned(),
            outcome,
            head: "abc".to_owned(),
            summary: "x".to_owned(),
            points: Vec::new(),
        },
        answers: None,
    }
}

fn message(words: &str) -> What {
    What::Message {
        to: "dev".to_owned(),
        words: words.to_owned(),
    }
}

fn restart(state: &str, words: &str) -> What {
    What::Restart {
        state: state.to_owned(),
        words: words.to_owned(),
    }
}

fn lost(why: &str) -> What {
    What::Lost {
        why: why.to_owned(),
    }
}

#[test]
fn a_journal_is_read_as_it_was_written() {
    let (_folder, path) = folder();
    let mut journal = Journal::open(&path).expect("a new journal");
    let answer = What::Answer {
        answers: "dev".to_owned(),
        words: "Keep\nthe old name.".to_owned(),
    };

    for (from, what) in [
        ("dev", report("code", Outcome::NeedsDecision)),
        (MAINTAINER, answer),
        ("dev", report("code", Outcome::Done)),
        (MAINTAINER, message("Drop this test.")),
        (MAINTAINER, restart("Review", "Read it again.")),
        ("dev", lost("the agent did not start: it ended at once")),
    ] {
        journal.push(from, what).expect("it is written");
    }

    let written = journal.entries().to_vec();

    drop(journal);

    let read = Journal::open(&path).expect("the same journal");

    assert_eq!(read.entries(), written);
    assert_eq!(read.entries()[3].n, 4);
}

#[test]
fn an_entry_has_the_form_of_the_note() {
    let (_folder, path) = folder();
    let mut journal = Journal::open(&path).expect("a new journal");

    journal
        .push(MAINTAINER, message("Drop this test."))
        .expect("it is written");
    journal
        .push(MAINTAINER, restart("Review", "Read it again."))
        .expect("it is written");
    journal.push("dev", lost("no")).expect("it is written");

    let at = |n: usize| journal.entries()[n].at.clone().expect("a time");

    assert_eq!(
        fs::read_to_string(&path).expect("the file"),
        format!(
            "{{\"n\":1,\"from\":\"maintainer\",\"at\":\"{}\",\"to\":\"dev\",\"words\":\"Drop this test.\"}}\n\
             {{\"n\":2,\"from\":\"maintainer\",\"at\":\"{}\",\"state\":\"Review\",\"words\":\"Read it again.\"}}\n\
             {{\"n\":3,\"from\":\"dev\",\"at\":\"{}\",\"why\":\"no\"}}\n",
            at(0),
            at(1),
            at(2)
        )
    );
}

/// The time of an entry is in UTC, to the second, such as `2026-12-23T10:04:05Z`.
fn is_a_time(at: &str) -> bool {
    let digits =
        |range: std::ops::Range<usize>| at[range].bytes().all(|byte| byte.is_ascii_digit());
    let bytes = at.as_bytes();

    at.len() == 20
        && [
            (4, b'-'),
            (7, b'-'),
            (10, b'T'),
            (13, b':'),
            (16, b':'),
            (19, b'Z'),
        ]
        .iter()
        .all(|&(i, byte)| bytes[i] == byte)
        && [0..4, 5..7, 8..10, 11..13, 14..16, 17..19]
            .into_iter()
            .all(digits)
}

#[test]
fn an_entry_has_the_time_flow_wrote_it() {
    let (_folder, path) = folder();
    let mut journal = Journal::open(&path).expect("a new journal");
    let at = journal
        .push(MAINTAINER, message("x"))
        .expect("written")
        .at
        .clone()
        .expect("a time");

    assert!(is_a_time(&at), "{at}");

    drop(journal);

    let read = Journal::open(&path).expect("the same journal");

    assert_eq!(read.entries()[0].at.as_deref(), Some(at.as_str()));
}

#[test]
fn an_entry_of_an_older_journal_has_no_time() {
    let (_folder, path) = folder();
    let line = r#"{"n":1,"from":"maintainer","to":"dev","words":"x"}"#;

    fs::write(&path, format!("{line}\n")).expect("it writes");

    let journal = Journal::open(&path).expect("the journal");

    assert_eq!(journal.entries()[0].at, None);
    assert_eq!(journal.entries()[0].what, message("x"));
}

/// The journal of a run that holds it is read too, such as a run under way, as it is kept.
#[test]
fn a_journal_is_read_while_it_is_open() {
    let (_folder, path) = folder();
    let mut journal = Journal::open(&path).expect("a new journal");

    journal
        .push("dev", report("code", Outcome::Done))
        .expect("written");
    journal.push(MAINTAINER, message("x")).expect("written");

    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("the file");

    // An entry that flow is writing, not yet whole.
    file.write_all(br#"{"n":3,"from":"#).expect("a piece");

    assert_eq!(read(&path).expect("it reads"), journal.entries());
    assert_eq!(
        fs::read_to_string(&path).expect("the file").lines().count(),
        3,
        "nothing is cut"
    );
}

#[test]
fn a_wrong_line_is_refused_with_its_place_when_read() {
    let (_folder, path) = folder();
    let first = r#"{"n":1,"from":"maintainer","to":"dev","words":"x"}"#;

    fs::write(&path, format!("{first}\n{first}\n")).expect("the file");

    let error = read(&path).expect_err("a wrong number").to_string();

    assert!(
        error.contains("journal.jsonl:2: the entry has the number 1"),
        "{error}"
    );
}

/// The points of a journal written when flow had its own kinds are read as those that a workflow declares.
#[test]
fn a_journal_written_before_the_kinds_of_points_reads_the_same() {
    let (_folder, path) = folder();
    let line = r#"{"n":1,"from":"general","report":{"task":"review","outcome":"done","head":"abc","summary":"s","points":[{"kind":"finding","text":"x","id":"F1","severity":"high","where":"a.rs:1","again":"F0"},{"kind":"question","text":"q","options":["a","b"]}]}}"#;

    fs::write(&path, format!("{line}\n")).expect("it writes");

    let journal = Journal::open(&path).expect("the journal");
    let (_, report) = reports(journal.entries()).next().expect("a report");
    let finding = &report.points[0];

    assert_eq!(finding.kind, "finding");
    assert_eq!(finding.text("severity"), Some("high"));
    assert_eq!(finding.text("again"), Some("F0"));
    assert_eq!(report.points[1].texts("options"), ["a", "b"]);
}

#[test]
fn a_guard_sees_only_the_tasks_that_are_over() {
    let (_folder, path) = folder();
    let mut journal = Journal::open(&path).expect("a new journal");

    for (from, what) in [
        ("dev", report("code", Outcome::NeedsDecision)),
        ("dev", report("code", Outcome::Failed)),
        ("dev", report("code", Outcome::Done)),
        (MAINTAINER, message("x")),
        ("dev", lost("x")),
        ("dev", report("fix", Outcome::NothingToDo)),
    ] {
        journal.push(from, what).expect("it is written");
    }

    let seen: Vec<(i64, &str)> = reports(journal.entries())
        .map(|(n, report)| (n, report.task.as_str()))
        .collect();

    assert_eq!(seen, [(3, "code"), (6, "fix")]);
}

#[test]
fn an_entry_cut_by_a_stop_is_dropped() {
    let (_folder, path) = folder();
    let mut journal = Journal::open(&path).expect("a new journal");

    journal.push(MAINTAINER, message("one")).expect("written");
    drop(journal);

    let whole = fs::read_to_string(&path).expect("the file");

    // A long piece: the next entry, shorter, must leave nothing of it.
    fs::write(
        &path,
        format!("{whole}{{\"n\":2,\"from\":\"{}", "x".repeat(500)),
    )
    .expect("cut");

    let mut journal = Journal::open(&path).expect("the piece is dropped");

    assert_eq!(journal.entries().len(), 1);

    journal.push(MAINTAINER, message("two")).expect("written");

    let written = journal.entries().to_vec();

    drop(journal);

    let read = Journal::open(&path).expect("a whole journal");

    assert_eq!(read.entries(), written);
    assert_eq!(read.entries().len(), 2);
}

#[test]
fn a_wrong_line_is_refused_with_its_place() {
    let first = r#"{"n":1,"from":"maintainer","to":"dev","words":"x"}"#;

    for (line, expected) in [
        ("nope", "journal.jsonl:2: expected"),
        (first, "journal.jsonl:2: the entry has the number 1"),
        (r#"{"n":2,"from":"dev"}"#, "journal.jsonl:2: "),
    ] {
        let (_folder, path) = folder();

        fs::write(&path, format!("{first}\n{line}\n")).expect("the file");

        let error = Journal::open(&path).expect_err(line).to_string();

        assert!(error.contains(expected), "{line}: {error}");
    }
}

/// Whether a guard sees an `again` in the first point of `report`.
fn has_again(report: &impl serde::Serialize) -> bool {
    let guard = cel::Program::compile("report.points.exists(p, has(p.again))").expect("CEL");
    let mut context = cel::Context::default();

    context.add_variable("report", report).expect("a value");

    guard.execute(&context).expect("true or false") == cel::Value::Bool(true)
}

/// In CEL, `has(p.again)` is true for a `null`. An agent may write one for a finding that is not of an earlier type.
#[test]
fn a_null_of_an_agent_is_not_there_for_a_guard() {
    let with = |again: &str| {
        format!(
            r#"{{"task": "review", "outcome": "done", "head": "abc", "summary": "x", "points": [
                {{"kind": "finding", "text": "x", "id": "F2", "severity": "high", "where": "a.rs:1"{again}}}
            ]}}"#
        )
    };

    let raw: serde_json::Value = serde_json::from_str(&with(r#", "again": null"#)).expect("JSON");

    assert!(
        has_again(&raw),
        "the trap: as the agent wrote it, the key is there"
    );

    for (again, expected) in [
        ("", false),
        (r#", "again": null"#, false),
        (r#", "again": "F1""#, true),
    ] {
        let (_folder, path) = folder();
        let mut journal = Journal::open(&path).expect("a new journal");
        let report = serde_json::from_str(&with(again)).expect("a report");

        journal
            .push(
                "reviewer",
                What::Report {
                    report,
                    answers: None,
                },
            )
            .expect("it is written");

        for _ in 0..2 {
            let (_, report) = reports(journal.entries()).next().expect("the report");

            assert_eq!(has_again(report), expected, "{again}");

            drop(journal);
            journal = Journal::open(&path).expect("the same journal");
        }
    }
}

#[test]
fn a_journal_is_opened_once_at_a_time() {
    let (_folder, path) = folder();
    let journal = Journal::open(&path).expect("a new journal");

    let error = Journal::open(&path).expect_err("it is open").to_string();

    assert!(error.contains("journal.jsonl is open already"), "{error}");

    drop(journal);
    Journal::open(&path).expect("it is free");
}

#[test]
fn a_guard_can_count_with_the_number_of_an_entry() {
    let (_folder, path) = folder();
    let mut journal = Journal::open(&path).expect("a new journal");

    journal.push(MAINTAINER, message("x")).expect("written");

    let guard = cel::Program::compile("size(journal) - journal[0].n == 0").expect("CEL");
    let mut context = cel::Context::default();

    context
        .add_variable("journal", journal.entries())
        .expect("a value");

    assert_eq!(guard.execute(&context), Ok(cel::Value::Bool(true)));
}

/// Only the reports with points of the kind, each with those points only: the rest of each entry stays.
#[test]
fn the_points_of_a_kind_are_kept_over_the_whole_journal() {
    let point = |kind: &str| Point::new(kind, [("text", Said::from(kind))]);
    let with = |points: Vec<Point>, answers: Option<&str>| What::Report {
        report: Report {
            task: "code".to_owned(),
            outcome: Outcome::Done,
            head: "abc".to_owned(),
            summary: "x".to_owned(),
            points,
        },
        answers: answers.map(str::to_owned),
    };
    let (_folder, path) = folder();
    let mut journal = Journal::open(&path).expect("a new journal");

    for (from, what) in [
        ("dev", with(vec![point("finding"), point("question")], None)),
        (MAINTAINER, message("x")),
        ("dev", with(vec![point("finding")], None)),
        ("lead", with(vec![point("question")], Some("dev"))),
        ("dev", with(Vec::new(), None)),
    ] {
        journal.push(from, what).expect("written");
    }

    let entries = journal.entries().to_vec();
    let kept = with_points(entries.clone(), &["question".to_owned()]);
    let mut first = entries[0].clone();

    if let What::Report { report, .. } = &mut first.what {
        report.points.remove(0);
    }

    assert_eq!(kept, [first, entries[3].clone()]);
    assert_eq!(with_points(entries.clone(), &["none".to_owned()]), []);
    assert_eq!(with_points(entries.clone(), &[]), entries);
}
