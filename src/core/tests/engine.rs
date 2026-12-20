//! Takes the transitions of a workflow in chosen cases, and fills its prompts.

use Outcome::Done;
use flow_api::{Outcome, Point, Said};

use flow_core::journal::{Entry, What};
use flow_core::{Prompt, Workflow};
use made_up::{finding, push, report, run, step, words};
use workflows::{POINTS, TRANSLATION, parse};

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
fn another_workflow_takes_its_own_transitions() {
    let workflow = parse(TRANSLATION);
    let mut journal = Vec::new();

    push(&mut journal, report("translate", Done, 1, vec![]));
    assert_eq!(step(&workflow, "Draft", &journal).1, "Proofread");

    push(
        &mut journal,
        report("proofread", Done, 1, vec![finding("F1", "low", None)]),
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
        let guarded = TRANSLATION.replace("size(wrong) > 0 && size(all.proofread) < 10", guard);
        let workflow = parse(&format!("{guarded}{POINTS}"));
        let point = Point::new("follow_up", [("text", Said::from("x"))]);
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
    let workflow = parse(TRANSLATION);
    let mut journal = Vec::new();
    let trap = Point::new(
        "follow_up",
        [
            ("text", "a {{run.branch}} trap".into()),
            ("where", "a.rs:1".into()),
        ],
    );

    push(&mut journal, report("translate", Done, 1, vec![]));
    push(
        &mut journal,
        report("proofread", Done, 1, vec![finding("F1", "low", None), trap]),
    );

    for (prompt, expected) in [
        ("no value", "no value"),
        (
            "Fix #{{run.subject}} on {{ run.branch }}.",
            "Fix #12 on issue-12.",
        ),
        // The report of the task has not come: `previous` is the one that led to it.
        ("{{size(previous.points)}}{{previous.task}}", "2proofread"),
        (
            "{{previous.points.filter(p, p.kind == 'finding')}}",
            r#"[{"id":"F1","kind":"finding","severity":"low","text":"x","where":"a.rs:1"}]"#,
        ),
        ("{{previous.points[1].text}}", "a {{run.branch}} trap"),
        (
            "{{size(all.translate)}}{{last.translate.n}}{{last.maintainer.n}}",
            "110",
        ),
        ("{{'{{'}} }}", "{{ }}"),
    ] {
        assert_eq!(fill(&workflow, prompt, &journal), expected, "{prompt}");
    }
}

#[test]
fn a_wrong_prompt_is_refused() {
    let workflow = parse(TRANSLATION);

    for (prompt, expected) in [
        (
            "a\n{{nobody}}",
            "2: \"nobody\" is not a let, nor a name that flow gives",
        ),
        (
            "{{run.brnch}}\n{{previous.hed}}",
            "1: run has no key \"brnch\"\n2: a report has no key \"hed\"",
        ),
        // The report of the task has not come, nor in a `let`.
        (
            "{{report.task}}\n{{size(wrong)}}",
            "1: \"report\" is for the guards and the rules: a prompt reads \"previous\", the report before its task\n\
             2: \"report\" is for the guards and the rules: a prompt reads \"previous\", the report before its task",
        ),
        ("a\n\n{{run.branch", "3: `{{` with no `}}`"),
    ] {
        let problems = Prompt::parse(prompt, &workflow).expect_err(prompt);

        assert_eq!(problems.to_string(), expected);
    }

    Prompt::parse("{{}}", &workflow).expect_err("no expression");
}

/// The maintainer may send the run to any state, with words for its agent: flow gives them, whatever the prompt says,
/// until the task is over.
#[test]
fn each_prompt_gives_the_words_of_the_maintainer() {
    let mut journal = Vec::new();
    let sent = |words: &str| What::Restart {
        state: "Draft".to_owned(),
        words: words.to_owned(),
    };
    let workflow = parse(TRANSLATION);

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
}

/// A prompt can be sent before the first report: `previous` is then empty.
#[test]
fn a_prompt_with_no_report_yet_is_told() {
    let workflow = parse(TRANSLATION);

    assert_eq!(
        fill(
            &workflow,
            "{{all.maintainer}} {{previous.points}} {{previous.task}}.",
            &[]
        ),
        "[] [] ."
    );
}
