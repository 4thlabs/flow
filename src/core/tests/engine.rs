//! Takes the transitions of a workflow in chosen cases, and fills its prompts.

use Outcome::{Done, NothingToDo};
use Severity::{High, Low};
use flow_api::{Outcome, Point, Severity};
use std::path::Path;

use flow_core::journal::{Entry, What};
use flow_core::workflow::Loaded;
use flow_core::{Prompt, Workflow};
use made_up::{finding, push, report, run, step, words};
use workflows::{TRANSLATION, parse, ultra};

#[path = "fixtures/reports.rs"]
mod made_up;
#[path = "fixtures/workflows.rs"]
mod workflows;

/// `text` filled as a prompt.
fn fill(workflow: &Workflow, text: &str, journal: &[Entry]) -> String {
    let prompt = Prompt::parse(text, workflow).unwrap_or_else(|problems| panic!("{problems}"));

    prompt
        .fill(workflow, journal, &run())
        .unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn each_case_takes_its_transition() {
    let high = || vec![finding("F1", High, None)];
    let low = || vec![finding("F9", Low, None)];
    let again = |id| vec![finding(id, High, Some("F1"))];
    let code = |outcome| report("code", outcome, 1, vec![]);
    let review = |points| report("review", Done, 1, points);
    let pr = |points| report("pr", Done, 1, points);
    let merge = |points| report("merge", Done, 1, points);
    let fix = |head| report("fix", Done, head, vec![]);
    let study = || report("study", Done, 2, vec![]);
    let stuck = || report("stuck", Done, 2, vec![]);
    let workflow = parse(ultra());

    for (state, what, expected) in [
        ("Dev", vec![code(Done)], "D1"),
        ("Dev", vec![code(NothingToDo)], "D2"),
        ("Review", vec![review(vec![])], "R1"),
        ("Review", vec![review(low())], "R1"),
        ("Review", vec![review(high())], "R5"),
        ("Review", vec![review([low(), high()].concat())], "R5"),
        (
            "Review",
            vec![
                review(high()),
                fix(2),
                review(high()),
                fix(2),
                review(low()),
            ],
            "R1",
        ),
        (
            "Review",
            vec![
                review(high()),
                fix(2),
                review(vec![finding("F2", High, None)]),
            ],
            "R5",
        ),
        (
            "Review",
            vec![review(high()), fix(2), review(again("F2"))],
            "R3",
        ),
        (
            "Review",
            vec![
                review(high()),
                review(again("F2")),
                study(),
                review(again("F3")),
            ],
            "R4",
        ),
        (
            "Review",
            vec![review(high()), review(low()), review(again("F3"))],
            "R2",
        ),
        ("Fix", vec![review(high()), fix(1)], "F0"),
        (
            "Fix",
            vec![review(vec![]), pr(low()), words(), merge(low()), fix(1)],
            "F0",
        ),
        ("Fix", vec![review(vec![]), pr(low()), fix(2)], "F1"),
        ("Fix", vec![words(), review(low()), fix(2)], "F1"),
        ("Fix", vec![review(high()), fix(2)], "F2"),
        (
            "Fix",
            vec![review(vec![]), words(), pr(low()), fix(2)],
            "F2",
        ),
        (
            "Fix",
            vec![review(vec![]), pr(vec![]), words(), merge(low()), fix(2)],
            "F2",
        ),
        (
            "Fix",
            vec![review(high()), review(high()), review(high()), fix(2)],
            "F3",
        ),
        ("PR", vec![review(vec![]), pr(vec![])], "P5"),
        ("PR", vec![review(vec![]), pr(high())], "P1"),
        (
            "PR",
            vec![
                review(vec![]),
                pr(high()),
                pr(high()),
                pr(high()),
                pr(high()),
            ],
            "P3",
        ),
        // Those with no finding do not count, nor those before the maintainer was told.
        (
            "PR",
            vec![pr(vec![]), pr(vec![]), pr(vec![]), pr(high())],
            "P1",
        ),
        (
            "PR",
            [vec![pr(high()); 4], vec![stuck(), fix(2), pr(high())]].concat(),
            "P1",
        ),
        (
            "PR",
            [vec![pr(high()); 4], vec![stuck()], vec![pr(high()); 4]].concat(),
            "P3",
        ),
        ("Merge", vec![merge(vec![])], "M1"),
        ("Merge", vec![report("merge", NothingToDo, 1, vec![])], "M2"),
        ("Merge", vec![words(), merge(high())], "M3"),
    ] {
        let mut journal = Vec::new();

        if state != "Dev" {
            push(&mut journal, code(Done));
        }

        for what in what {
            push(&mut journal, what);
        }

        assert_eq!(
            step(&workflow, state, &journal).0,
            expected,
            "{state}: {journal:#?}"
        );
    }
}

#[test]
fn fast_reviews_once_then_looks_at_the_pull_request() {
    let high = || vec![finding("F1", High, None)];
    let low = || vec![finding("F9", Low, None)];
    let review = |points| report("review", Done, 1, points);
    let pr = |points| report("pr", Done, 1, points);
    let merge = |outcome, points| report("merge", outcome, 1, points);
    let fix = || report("fix", Done, 2, vec![]);
    let stuck = || report("stuck", Done, 2, vec![]);
    let four = || vec![pr(high()), pr(low()), pr(high()), pr(low())];
    let workflow = parse(include_str!("../../../workflows/fast/workflow.toml"));

    for (state, what, expected) in [
        ("Dev", vec![report("code", Done, 1, vec![])], "D1"),
        ("Dev", vec![report("code", NothingToDo, 1, vec![])], "D2"),
        ("Review", vec![review(low())], "R1"),
        ("Review", vec![review([low(), high()].concat())], "R2"),
        ("Fix", vec![review(high()), fix()], "F1"),
        ("PR", vec![pr(vec![])], "P2"),
        ("PR", vec![pr(low())], "P1"),
        ("PR", four(), "P3"),
        // Those with no finding do not count, nor those before the maintainer was told.
        (
            "PR",
            vec![pr(vec![]), pr(vec![]), pr(vec![]), pr(high())],
            "P1",
        ),
        (
            "PR",
            [four(), vec![stuck(), fix(), pr(high())]].concat(),
            "P1",
        ),
        ("PR", [four(), vec![stuck()], four()].concat(), "P3"),
        ("Merge", vec![merge(Done, vec![])], "M1"),
        ("Merge", vec![merge(NothingToDo, vec![])], "M2"),
        ("Merge", vec![merge(Done, high())], "M3"),
    ] {
        let mut journal = Vec::new();

        for what in what {
            push(&mut journal, what);
        }

        assert_eq!(
            step(&workflow, state, &journal).0,
            expected,
            "{state}: {journal:#?}"
        );
    }
}

/// The pull request and the question of the merge tell the maintainer of it.
#[test]
fn a_high_that_nobody_fixed_is_left() {
    let mut journal = Vec::new();
    let fixed = Point::Fixed {
        text: "x".to_owned(),
        id: "F1".to_owned(),
        detail: None,
    };

    let highs = vec![finding("F1", High, None), finding("F2", High, None)];

    push(&mut journal, report("review", Done, 1, highs));
    push(&mut journal, report("fix", Done, 2, vec![fixed]));

    for workflow in [
        parse(ultra()),
        parse(include_str!("../../../workflows/fast/workflow.toml")),
    ] {
        let left = fill(&workflow, "{{left}}", &journal);

        assert!(left.contains("F2") && !left.contains("F1"), "{left}");
    }

    // The next review of `ultra` finds it again: its fix did not work.
    let again = vec![finding("F1", High, Some("F1"))];

    push(&mut journal, report("review", Done, 2, again));

    let left = fill(&parse(ultra()), "{{left}}", &journal);

    assert!(left.contains("F1"), "{left}");
}

#[test]
fn another_workflow_takes_its_own_transitions() {
    let workflow = parse(TRANSLATION);
    let mut journal = Vec::new();

    push(&mut journal, report("translate", Done, 1, vec![]));
    assert_eq!(step(&workflow, "Draft", &journal).1, "Proofread");

    push(
        &mut journal,
        report("proofread", Done, 1, vec![finding("F1", Low, None)]),
    );
    assert_eq!(step(&workflow, "Proofread", &journal).1, "Draft");

    push(&mut journal, report("proofread", Done, 1, vec![]));
    assert_eq!(step(&workflow, "Proofread", &journal).1, "Published");

    let end = workflow.next(&workflow.states["Published"], &journal);

    assert!(end.expect("no guard").is_none());
}

#[test]
fn a_guard_with_no_value_is_told() {
    for (guard, expected) in [
        (
            "report.points.exists(p, p.again == 'F1')",
            "`report.points.exists(p, p.again == 'F1')` has no value: No such key: again",
        ),
        (
            "wrong[0].id == 'F1'",
            "`wrong[0].id == 'F1'` has no value: Index out of bounds: Int(0)",
        ),
        (
            "dyn(1)",
            "`dyn(1)` has no value: it gives neither true nor false",
        ),
    ] {
        let workflow = parse(&TRANSLATION.replace("size(wrong) > 0 && size(reports) < 10", guard));
        let point = Point::FollowUp {
            text: "x".to_owned(),
            r#where: "a.rs:1".to_owned(),
            detail: None,
        };
        let mut journal = Vec::new();

        push(&mut journal, report("proofread", Done, 1, vec![point]));

        let error = workflow
            .next(&workflow.states["Proofread"], &journal)
            .expect_err(guard);

        assert_eq!(error.to_string(), expected);
    }
}

#[test]
fn a_prompt_is_filled() {
    let workflow = parse(ultra());
    let mut journal = Vec::new();
    let trap = Point::FollowUp {
        text: "a {{run.branch}} trap".to_owned(),
        r#where: "a.rs:1".to_owned(),
        detail: None,
    };

    push(&mut journal, report("code", Done, 1, vec![]));
    push(
        &mut journal,
        report("review", Done, 1, vec![finding("F1", Low, None), trap]),
    );

    for (prompt, expected) in [
        ("no value", "no value"),
        (
            "Fix #{{run.subject}} on {{ run.branch }}.",
            "Fix #12 on issue-12.",
        ),
        ("{{size(to_fix)}}{{report.task}}", "1review"),
        (
            "{{to_fix}}",
            r#"[{"id":"F1","kind":"finding","severity":"low","text":"x","where":"a.rs:1"}]"#,
        ),
        ("{{report.points[1].text}}", "a {{run.branch}} trap"),
        ("{{'{{'}} }}", "{{ }}"),
    ] {
        assert_eq!(fill(&workflow, prompt, &journal), expected, "{prompt}");
    }
}

#[test]
fn a_wrong_prompt_is_refused() {
    let workflow = parse(ultra());

    for (prompt, expected) in [
        (
            "a\n{{nobody}}",
            "2: \"nobody\" is not a let, nor a name that flow gives",
        ),
        (
            "{{run.brnch}}\n{{report.hed}}",
            "1: run has no key \"brnch\"\n2: a report has no key \"hed\"",
        ),
        ("a\n\n{{run.branch", "3: `{{` with no `}}`"),
    ] {
        let problems = Prompt::parse(prompt, &workflow).expect_err(prompt);

        assert_eq!(problems.to_string(), expected);
    }

    Prompt::parse("{{}}", &workflow).expect_err("no expression");
}

/// The maintainer may send the run to the study or to the issues after any task: they read the last review, without what
/// was fixed since.
#[test]
fn the_study_and_the_issues_read_the_last_review() {
    let mut journal = Vec::new();
    let fixed = Point::Fixed {
        text: "x".to_owned(),
        id: "F2".to_owned(),
        detail: None,
    };
    let found = vec![
        finding("F1", High, Some("F0")),
        finding("F2", High, Some("F0")),
        finding("F3", High, None),
        finding("F4", Low, None),
    ];

    push(&mut journal, report("review", Done, 1, found));
    push(&mut journal, report("fix", Done, 2, vec![fixed]));

    let workflow = parse(ultra());
    let ids = |text: &str| {
        let ids = ["F1", "F2", "F3", "F4"].into_iter();

        ids.filter(|id| text.contains(id)).collect::<Vec<_>>()
    };

    assert_eq!(
        ids(&fill(&workflow, "{{open_highs}}", &journal)),
        ["F1", "F3"]
    );
    assert_eq!(ids(&fill(&workflow, "{{open_back}}", &journal)), ["F1"]);
}

/// The maintainer may send the run to any state, with words for its agent: flow gives them, whatever the prompt says,
/// until the task is over.
#[test]
fn each_prompt_gives_the_words_of_the_maintainer() {
    let mut journal = Vec::new();
    let sent = |words: &str| What::Restart {
        state: "Dev".to_owned(),
        words: words.to_owned(),
    };
    let workflow = parse(ultra());

    push(&mut journal, sent("Rename it."));
    assert_eq!(
        fill(&workflow, "Fix it.", &journal),
        "Fix it.\n\nThe maintainer sent the run to this task, and said: Rename it.\n"
    );

    push(&mut journal, words());
    assert!(fill(&workflow, "Fix it.", &journal).ends_with("said: Rename it.\n"));

    push(&mut journal, report("code", Done, 1, vec![]));
    assert_eq!(fill(&workflow, "Fix it.", &journal), "Fix it.");

    push(&mut journal, sent(""));
    assert_eq!(fill(&workflow, "Fix it.", &journal), "Fix it.");

    journal.truncate(1);

    for name in ["fast", "ultra"] {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../workflows")
            .join(name);
        let loaded = Loaded::open(&folder).unwrap_or_else(|error| panic!("{error}"));

        for (task, prompt) in &loaded.prompts {
            let text = prompt.fill(&loaded.workflow, &journal, &run());
            let text = text.unwrap_or_else(|error| panic!("{name}, {task}: {error}"));

            assert!(text.contains("Rename it."), "{name}, {task}: {text}");
        }
    }
}

/// A prompt can be sent before the first report: `report` is then empty, for each workflow.
#[test]
fn a_prompt_with_no_report_yet_is_told() {
    let workflow = parse(ultra());

    assert_eq!(fill(&workflow, "{{to_fix}} {{said}}", &[]), "[] []");
    assert_eq!(
        fill(
            &workflow,
            "{{findings}} {{report.points}} {{report.task}}.",
            &[]
        ),
        "[] [] ."
    );
}
