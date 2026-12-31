//! Runs `flow test` on small workflows that it writes: one that passes, one with a wrong case, one whose `cases.toml`
//! does not parse, and one whose run goes round.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

/// A workflow that writes once, then ends. `{line}` is the line that a run takes from `Write`.
const ONCE: &str = r#"description = "Writes once."
first = "Write"

[state.Write]
do = "write"
next = [{ id = "W1", to = "{line}" }]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer" }
"#;

/// The folder `name` in `place`, with a workflow whose line from `Write` goes to `to`, and `files`.
fn workflow(place: &TempDir, name: &str, to: &str, files: &[(&str, &str)]) -> String {
    let folder = place.path().join(name);

    fs::create_dir(&folder).expect("a folder");
    fs::write(folder.join("workflow.toml"), ONCE.replace("{line}", to)).expect("it writes");
    fs::write(folder.join("write.md"), "Write.").expect("it writes");

    for (file, text) in files {
        fs::write(folder.join(file), text).expect("it writes");
    }

    folder.display().to_string()
}

/// `flow` with `args`, and what it printed, its standard output then its standard error.
fn flow(args: &[&str]) -> (Output, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_flow"))
        .args(args)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")))
        .output()
        .expect("flow runs");
    let printed = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);

    (output, printed)
}

#[test]
fn a_workflow_that_passes() {
    let place = tempfile::tempdir().expect("a folder");
    let folder = workflow(&place, "pass", "End", &[]);
    let (output, printed) = flow(&["test", &folder]);

    assert!(output.status.success(), "{printed}");
    assert!(
        printed.contains("pass: at most ") && printed.contains(", 1 when each finds something"),
        "{printed}"
    );
}

#[test]
fn a_wrong_case_fails() {
    let place = tempfile::tempdir().expect("a folder");
    let cases = r#"
[[case]]
state = "Write"
journal = [{ task = "write" }]
expect = "W9"
"#;
    let folder = workflow(&place, "wrong", "End", &[("cases.toml", cases)]);
    let (output, printed) = flow(&["test", &folder]);

    assert!(!output.status.success(), "{printed}");
    assert!(
        printed.contains("wrong, case 1 at Write: takes W1, not W9"),
        "{printed}"
    );
    // The simulation runs even when a case is wrong.
    assert!(printed.contains("wrong: at most "), "{printed}");
    assert!(printed.contains("1 wrong case and 0 failures"), "{printed}");
}

#[test]
fn a_cases_toml_that_does_not_parse_stops_it() {
    let place = tempfile::tempdir().expect("a folder");
    let folder = workflow(&place, "unread", "End", &[("cases.toml", "most = \n")]);
    let (output, printed) = flow(&["test", &folder]);
    let path = Path::new(&folder).join("cases.toml");

    assert!(!output.status.success(), "{printed}");
    assert!(
        printed.contains(&format!("{}: ", path.display())),
        "{printed}"
    );
    // Neither the cases nor the runs, which would fail with no `stuck` nor `most`.
    assert!(!printed.contains("at most"), "{printed}");
    assert!(!printed.contains("seed"), "{printed}");
    assert!(printed.contains("0 wrong cases and 1 failure"), "{printed}");
}

#[test]
fn a_run_that_goes_round_fails_with_its_seed() {
    let place = tempfile::tempdir().expect("a folder");
    let folder = workflow(&place, "round", "Write", &[]);
    let (output, printed) = flow(&["test", &folder, "--seed", "12"]);

    assert!(!output.status.success(), "{printed}");
    assert!(
        printed.contains("round, seed 12: the run goes round, with nobody told"),
        "{printed}"
    );
}

/// clap says what is wrong, and where the help is.
#[test]
fn a_wrong_call_says_where_the_help_is() {
    let place = tempfile::tempdir().expect("a folder");
    let folder = workflow(&place, "pass", "End", &[]);

    for args in [
        &["test", &folder, "--runs", "3", "--seed", "1"][..],
        &["test", &folder, "--runs", "many"],
        &["test"],
    ] {
        let (output, printed) = flow(args);

        assert!(!output.status.success(), "{printed}");
        assert!(
            printed.contains("error: ") && printed.contains("try '--help'"),
            "{printed}"
        );
    }
}
