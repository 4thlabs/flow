//! Random runs of small workflows, with made-up reports: each is checked as a real one, and a run that goes wrong gives
//! its seed.

use std::fs;
use std::path::Path;

use flow_core::workflow::Loaded;
use flow_test::{Cases, Failure, Seeds, Summary, Wrong, simulate};

/// Writes `files` in `folder`, each a name and its text.
fn write(folder: &Path, files: &[(&str, &str)]) {
    for (file, text) in files {
        fs::write(folder.join(file), text).expect("it writes");
    }
}

/// A workflow whose writer may ask the check twice in each of its turns, and writes 3 times when each check finds
/// something.
const ASKS: &str = r#"description = "Writes, with checks."
first = "Write"

[state.Write]
do = "write"
next = [
  { id = "W1", if = "size(report.points('finding')) > 0 && size(all.write) < 3", to = "Write" },
  { id = "W2", to = "End" },
]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high", stateless = false }
reader = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer", asks = { check = 2 } }
check = { prompt = "check.md", agent = "reader" }

[points.finding]
about = "Something to fix."
keys = { id = "text: Its name." }
"#;

#[test]
fn an_agent_asks_and_each_answer_counts() {
    let folder = tempfile::tempdir().expect("a folder");

    write(
        folder.path(),
        &[
            ("workflow.toml", ASKS),
            (
                "write.md",
                "Write. The check said {{ last.check.summary }}.",
            ),
            ("check.md", "Check."),
        ],
    );

    let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
    let cases = Cases::parse("most = 9").expect("cases");

    // The usual runs check each question and each answer, and the hard ones refuse a third question too.
    for seed in 1..=40 {
        let summary =
            simulate("asks", &loaded, &cases, Seeds::One(seed)).unwrap_or_else(|failures| {
                panic!(
                    "{}",
                    failures
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            });

        // 3 writes, and 2 answers before each.
        assert_eq!(summary.hard_quiet, 9);
    }
}

/// A workflow whose findings are fixed by replies that name them, and fixed again until none is open.
const REPLIES: &str = r#"description = "Writes, then fixes what the check finds."
first = "Check"

[let]
open = "all.check.points('finding').filter(f, !all.fix.points('reply').exists(r, r.fixes == f.id || f.id in r.also))"

[state.Check]
do = "check"
next = [
  { id = "C1", if = "size(open) > 0 && size(all.check) < 4", to = "Fix" },
  { id = "C2", to = "End" },
]

[state.Fix]
do = "fix"
next = [{ id = "X1", to = "Check" }]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
check = { prompt = "check.md", agent = "writer" }
fix = { prompt = "fix.md", agent = "writer" }

[points.finding]
about = "Something to fix."
keys = { id = "id: Its name.", again = "ref finding?: The same one, found before." }

[points.reply]
about = "A fix."
keys = { fixes = "ref finding: The finding fixed.", also = "refs finding: Others fixed with it." }
"#;

#[test]
fn a_made_up_point_names_points_that_exist() {
    let folder = tempfile::tempdir().expect("a folder");

    write(
        folder.path(),
        &[
            ("workflow.toml", REPLIES),
            ("check.md", "Check."),
            ("fix.md", "Fix {{ open.map(f, f.id) }}."),
        ],
    );

    let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
    let cases = Cases::parse("most = 9").expect("cases");

    // Each made-up report is checked as a real one: a name that does not exist would be refused each time.
    let summary = simulate("replies", &loaded, &cases, Seeds::Default).unwrap_or_else(|failures| {
        panic!(
            "{}",
            failures
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        )
    });

    assert!(summary.never.is_empty(), "{summary}");
}

/// A workflow that writes again and again, as its end is never reached, and tells nobody: it has no `stuck`.
const ROUND: &str = r#"description = "Writes for ever."
first = "Write"

[state.Write]
do = "write"
next = [
  { id = "W1", if = "size(all.write) > 1000", to = "End" },
  { id = "W2", to = "Write" },
]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer" }
"#;

#[test]
fn a_run_that_goes_round_gives_its_seed() {
    let folder = tempfile::tempdir().expect("a folder");

    write(
        folder.path(),
        &[("workflow.toml", ROUND), ("write.md", "Write.")],
    );

    let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
    let cases = Cases::parse("").expect("cases");
    let failures =
        simulate("round", &loaded, &cases, Seeds::One(12)).expect_err("the run goes round");

    assert_eq!(failures.len(), 1);
    assert!(
        matches!(
            &failures[0],
            Failure::Run { seed: 12, wrong, .. } if matches!(**wrong, Wrong::GoesRound)
        ),
        "{:?}",
        failures[0]
    );
    assert_eq!(
        failures[0].to_string(),
        "round, seed 12: the run goes round, with nobody told"
    );

    // Each core stops at its first seed that goes wrong, and their failures come in the order of the seeds.
    let failures =
        simulate("round", &loaded, &cases, Seeds::Default).expect_err("each run goes round");
    let seeds: Vec<u64> = failures
        .iter()
        .map(|failure| match failure {
            Failure::Run { seed, .. } => *seed,
            failure => panic!("{failure}"),
        })
        .collect();
    let first: Vec<u64> = (1..=seeds.len() as u64).collect();

    assert_eq!(seeds, first);
}

#[test]
fn a_hard_run_over_most_gives_its_seed() {
    let folder = tempfile::tempdir().expect("a folder");

    write(
        folder.path(),
        &[
            ("workflow.toml", ASKS),
            (
                "write.md",
                "Write. The check said {{ last.check.summary }}.",
            ),
            ("check.md", "Check."),
        ],
    );

    let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
    // The hard run does 9 tasks, with the maintainer told nothing: 3 writes, and 2 answers before each.
    let cases = Cases::parse("most = 8").expect("cases");
    let failures =
        simulate("asks", &loaded, &cases, Seeds::One(5)).expect_err("the hard run does 9 tasks");

    assert_eq!(failures.len(), 1);
    assert!(
        matches!(
            &failures[0],
            Failure::Run { seed: 5, wrong, .. } if matches!(**wrong, Wrong::Quiet(9))
        ),
        "{:?}",
        failures[0]
    );
    assert_eq!(
        failures[0].to_string(),
        "asks, seed 5: 9 tasks with the maintainer told nothing"
    );
}

/// A workflow whose guard parses, but divides by zero after the first write.
const ZERO: &str = r#"description = "Writes, and divides by zero."
first = "Write"

[state.Write]
do = "write"
next = [
  { id = "W1", if = "1 / (size(all.write) - 1) > 0", to = "End" },
  { id = "W2", to = "End" },
]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer" }
"#;

#[test]
fn a_guard_with_no_value_gives_its_seed() {
    let folder = tempfile::tempdir().expect("a folder");

    write(
        folder.path(),
        &[("workflow.toml", ZERO), ("write.md", "Write.")],
    );

    let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
    let cases = Cases::parse("").expect("cases");
    let failures =
        simulate("zero", &loaded, &cases, Seeds::One(3)).expect_err("the guard has no value");

    assert_eq!(failures.len(), 1);
    assert!(
        matches!(
            &failures[0],
            Failure::Run { seed: 3, wrong, .. }
                if matches!(&**wrong, Wrong::Guard { state, .. } if state == "Write")
        ),
        "{:?}",
        failures[0]
    );

    let text = failures[0].to_string();

    assert!(
        text.starts_with("zero, seed 3: Write: `1 / (size(all.write) - 1) > 0` has no value: "),
        "{text}"
    );
}

/// A workflow whose first line no run takes: the run has always written once.
const NEVER: &str = r#"description = "Writes once."
first = "Write"

[state.Write]
do = "write"
next = [
  { id = "W1", if = "size(all.write) > 1000", to = "Write" },
  { id = "W2", to = "End" },
]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer" }
"#;

#[test]
fn a_line_never_taken_keeps_the_summary() {
    let folder = tempfile::tempdir().expect("a folder");

    write(
        folder.path(),
        &[("workflow.toml", NEVER), ("write.md", "Write.")],
    );

    let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
    let cases = Cases::parse("").expect("cases");
    let line = |summary: &Summary| {
        format!(
            "never: at most {} tasks with the maintainer told nothing, 1 when each finds something",
            summary.quiet
        )
    };

    // With many runs, the line never taken is a failure, and the summary is still given, with no line of its own.
    let summary = simulate("never", &loaded, &cases, Seeds::Runs(10)).expect("each run ends");
    let failure = summary.never_taken().expect("W1 is never taken");

    assert_eq!(summary.to_string(), line(&summary));
    assert_eq!(failure.to_string(), "never: never taken: [\"W1\"]");

    // With the default seeds, it is a line of the summary.
    let summary = simulate("never", &loaded, &cases, Seeds::Default).expect("each run ends");

    assert!(summary.never_taken().is_none());
    assert_eq!(
        summary.to_string(),
        format!("{}\nnever: never taken: [\"W1\"]", line(&summary))
    );
}

/// A workflow that writes 3 times, its prompt given by each test.
const THRICE: &str = r#"description = "Writes 3 times."
first = "Write"

[state.Write]
do = "write"
next = [
  { id = "W1", if = "size(all.write) < 3", to = "Write" },
  { id = "W2", to = "End" },
]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high", stateless = false }

[tasks]
write = { prompt = "write.md", agent = "writer" }

[points.finding]
about = "Something to fix."
keys = { id = "text: Its name." }
"#;

#[test]
fn a_prompt_that_gives_two_reports_of_a_task_gives_its_seed() {
    let folder = tempfile::tempdir().expect("a folder");
    let simulated = |prompt: &str| {
        write(
            folder.path(),
            &[("workflow.toml", THRICE), ("write.md", prompt)],
        );

        let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
        let cases = Cases::parse("").expect("cases");

        simulate("thrice", &loaded, &cases, Seeds::One(7))
    };

    // The same report given twice is one entry, and the points of every report are no report.
    for prompt in [
        "Write. {{ last.write }} {{ latest(last.write, last.write) }}",
        "Write. {{ all.write.points('finding') }}",
    ] {
        simulated(prompt).unwrap_or_else(|failures| panic!("{prompt}: {}", failures[0]));
    }

    for prompt in [
        "Write. {{ all.write }}",
        "Write. {{ run.stateless ? 'new' : all.write.map(r, r.summary) }}",
        "Write. {{ all }}",
    ] {
        let failures = simulated(prompt).expect_err("the prompt gives each write");

        assert_eq!(failures.len(), 1, "{prompt}");
        assert!(
            matches!(
                &failures[0],
                Failure::Run { seed: 7, wrong, .. }
                    if matches!(&**wrong, Wrong::Twice { task, twice, entries }
                        if task == "write" && twice == "write" && entries.len() == 2)
            ),
            "{prompt}: {:?}",
            failures[0]
        );
        assert!(
            failures[0]
                .to_string()
                .starts_with("thrice, seed 7: the prompt of write gives the reports [")
        );
    }
}

/// A workflow that publishes the work, and fixes it at most twice while it is red.
const PUBLISHES: &str = r#"description = "Writes, then publishes."
first = "Write"

[state.Write]
do = "write"
next = [{ id = "W1", to = "Publish" }]

[state.Publish]
do = "publish"
next = [
  { id = "P1", if = "report.outcome == 'failed' && size(all.publish) < 3", to = "Write" },
  { id = "P2", if = "report.outcome == 'failed'", to = "GivenUp" },
  { id = "P3", to = "End" },
]

[state.GivenUp]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer" }
publish = { forge = "publish.md" }

[points.finding]
about = "Something to fix."
keys = { id = "text: Its name." }
"#;

#[test]
fn a_task_with_no_agent_is_merged_or_red() {
    let folder = tempfile::tempdir().expect("a folder");

    write(
        folder.path(),
        &[
            ("workflow.toml", PUBLISHES),
            ("write.md", "Write. Red: {{ last.publish.summary }}."),
            (
                "publish.md",
                "{{ run.subject }}\n\n{{ last.write.summary }}",
            ),
        ],
    );

    let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
    let cases = Cases::parse("most = 6").expect("cases");
    let summary = simulate("publishes", &loaded, &cases, Seeds::Default)
        .unwrap_or_else(|failures| panic!("{}", failures[0]));

    // Each way is taken, and a hard run is always red: 3 times a write, then a publication.
    assert_eq!(summary.never, Vec::<String>::new());
    assert_eq!(summary.hard_quiet, 6);

    // The text is filled as a prompt is: one that gives no value is told.
    write(
        folder.path(),
        &[("publish.md", "{{ all.write[9].summary }}")],
    );

    let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
    let failures = simulate("publishes", &loaded, &cases, Seeds::One(1)).expect_err("no value");

    assert!(
        failures[0].to_string().contains("publish"),
        "{}",
        failures[0]
    );
}
