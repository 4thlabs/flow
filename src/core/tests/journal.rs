//! Writes a journal, and reads it again.

use std::fs;
use std::path::PathBuf;

use flow_api::{Outcome, Report};
use flow_core::Journal;
use flow_core::journal::{MAINTAINER, What};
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
            head: None,
            summary: "x".to_owned(),
            points: Vec::new(),
        },
    }
}

fn message(words: &str) -> What {
    What::Message {
        to: "dev".to_owned(),
        words: words.to_owned(),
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
    ] {
        journal.push(from, what).expect("it is written");
    }

    let read = Journal::open(&path).expect("the same journal");

    assert_eq!(read.entries(), journal.entries());
    assert_eq!(read.entries()[3].n, 4);
}

#[test]
fn an_entry_has_the_form_of_the_note() {
    let (_folder, path) = folder();
    let mut journal = Journal::open(&path).expect("a new journal");

    journal
        .push(MAINTAINER, message("Drop this test."))
        .expect("it is written");

    assert_eq!(
        fs::read_to_string(&path).expect("the file"),
        "{\"n\":1,\"from\":\"maintainer\",\"to\":\"dev\",\"words\":\"Drop this test.\"}\n"
    );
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
        ("dev", report("fix", Outcome::NothingToDo)),
    ] {
        journal.push(from, what).expect("it is written");
    }

    let seen: Vec<(usize, &str)> = journal
        .reports()
        .map(|(n, report)| (n, report.task.as_str()))
        .collect();

    assert_eq!(seen, [(3, "code"), (5, "fix")]);
}

#[test]
fn an_entry_cut_by_a_stop_is_dropped() {
    let (_folder, path) = folder();
    let mut journal = Journal::open(&path).expect("a new journal");

    journal.push(MAINTAINER, message("one")).expect("written");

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

    let read = Journal::open(&path).expect("a whole journal");

    assert_eq!(read.entries(), journal.entries());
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
