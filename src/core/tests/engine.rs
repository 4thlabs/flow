//! Takes the transitions of a workflow in chosen cases, and fills its prompts.

use Outcome::Done;
use flow_api::{Outcome, Point, Said};

use flow_core::journal::{Entry, What};
use flow_core::workflow::Memory;
use flow_core::{Prompt, Workflow};
use flow_test::{answer, push, question, report, run, step, words};
use made_up::finding;
use workflows::{POINTS, TRANSLATION, parse};

#[path = "fixtures/reports.rs"]
mod made_up;

/// What flow says after a prompt when the maintainer sent the run to its state, before their words.
const SENT: &str = "The maintainer sent the run to this task: no step of it led here, and what is above is what the \
                    run holds so far.";
#[path = "fixtures/workflows.rs"]
mod workflows;

/// `text` filled as a prompt.
fn fill(workflow: &Workflow, text: &str, journal: &[Entry], memory: &mut Memory) -> String {
    let prompt = Prompt::parse(text, workflow).unwrap_or_else(|problems| panic!("{problems}"));

    prompt
        .fill(workflow, journal, memory, &run())
        .unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn another_workflow_takes_its_own_transitions() {
    let workflow = parse(TRANSLATION);
    let mut journal = Vec::new();
    let mut memory = workflow.memory();

    push(&mut journal, report("translate", Done, 1, vec![]));
    assert_eq!(
        step(&workflow, "Draft", &journal, &mut memory)
            .expect("each guard has a value")
            .1,
        "Proofread"
    );

    push(
        &mut journal,
        report("proofread", Done, 1, vec![finding("F1", "low", None)]),
    );
    assert_eq!(
        step(&workflow, "Proofread", &journal, &mut memory)
            .expect("each guard has a value")
            .1,
        "Draft"
    );

    push(&mut journal, report("proofread", Done, 1, vec![]));
    assert_eq!(
        step(&workflow, "Proofread", &journal, &mut memory)
            .expect("each guard has a value")
            .1,
        "Published"
    );

    let end = workflow.next(&workflow.states["Published"], &journal, &mut memory);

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
        (
            "size(dyn([1]).since(report)) > 0",
            "`size(dyn([1]).since(report)) > 0` has no value: Error executing function 'since': it reads reports or messages",
        ),
        (
            "latest(report, dyn(report.head)).n > 0",
            "`latest(report, dyn(report.head)).n > 0` has no value: Error executing function 'latest': it reads reports or messages",
        ),
        (
            "size(dyn([report.head]).points('finding')) > 0",
            "`size(dyn([report.head]).points('finding')) > 0` has no value: Error executing function 'points': it is not a report",
        ),
    ] {
        let guarded = TRANSLATION.replace("size(wrong) > 0 && size(all.proofread) < 10", guard);
        let workflow = parse(&format!("{guarded}{POINTS}"));
        let point = Point::new("follow_up", [("text", Said::from("x"))]);
        let mut journal = Vec::new();
        let mut memory = workflow.memory();

        push(&mut journal, report("proofread", Done, 1, vec![point]));

        let error = workflow
            .next(&workflow.states["Proofread"], &journal, &mut memory)
            .expect_err(guard);

        assert_eq!(error.to_string(), expected);
    }
}

#[test]
fn a_prompt_is_filled() {
    let workflow = parse(TRANSLATION);
    let mut journal = Vec::new();
    let mut memory = workflow.memory();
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
            "Fix {{run.subject}} on {{ run.branch }}: {{run.brief}}.",
            "Fix #12 on issue-12: #12.",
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
        ("{{run.earlier}}{{size(run.earlier)}}", "[]0"),
        ("{{ size(run.earlier) > 0 ? run.earlier : 'none' }}", "none"),
    ] {
        assert_eq!(
            fill(&workflow, prompt, &journal, &mut memory),
            expected,
            "{prompt}"
        );
    }
}

/// `since`, `latest` and the points of a list of reports say "since" and "the last of them" with no loop on the `n` of
/// the entries.
#[test]
fn the_memory_gives_what_came_since_and_what_came_last() {
    let workflow = parse(&format!("{TRANSLATION}{POINTS}"));
    let mut journal = Vec::new();
    let mut memory = workflow.memory();

    // Before the first entry, each one is empty, with `n` 0: the first of them is the latest.
    for (prompt, expected) in [
        ("{{latest(last.translate, last.proofread).n}}", "0"),
        (
            "{{dyn(latest(last.maintainer, last.translate)).from}}",
            "maintainer",
        ),
        ("{{size(all.proofread.since(last.translate))}}", "0"),
        ("{{all.proofread.points('finding')}}", "[]"),
        // The latest of nothing is empty too.
        ("{{latest(all.proofread).n}}", "0"),
        ("{{latest(all.maintainer).words}}", ""),
        ("{{latest([]).n}}", "0"),
    ] {
        assert_eq!(
            fill(&workflow, prompt, &journal, &mut memory),
            expected,
            "{prompt}"
        );
    }

    let send = What::Restart {
        state: "Draft".to_owned(),
        words: "Again.".to_owned(),
    };

    push(&mut journal, report("translate", Done, 1, vec![]));
    push(
        &mut journal,
        report("proofread", Done, 1, vec![finding("F1", "low", None)]),
    );
    push(&mut journal, words());
    push(&mut journal, report("translate", Done, 2, vec![]));
    push(
        &mut journal,
        report(
            "proofread",
            Done,
            2,
            vec![finding("F2", "high", None), finding("F3", "low", None)],
        ),
    );
    push(&mut journal, send);
    push(&mut journal, report("translate", Done, 3, vec![]));

    for (prompt, expected) in [
        (
            "{{all.proofread.since(all.maintainer[0]).map(r, r.n)}}",
            "[5]",
        ),
        ("{{all.proofread.since(last.translate)}}", "[]"),
        (
            "{{all.proofread.since(all.translate[0]).map(r, r.n)}}",
            "[2,5]",
        ),
        (
            "{{all.maintainer.since(last.proofread).map(m, m.n)}}",
            "[6]",
        ),
        (
            "{{all.proofread.points('finding').map(p, p.id)}}",
            r#"["F1","F2","F3"]"#,
        ),
        (
            "{{all.proofread.since(all.translate[1]).points('finding').map(p, p.id)}}",
            r#"["F2","F3"]"#,
        ),
        ("{{all.proofread.points('follow_up')}}", "[]"),
        ("{{latest(last.translate, last.proofread).n}}", "7"),
        ("{{latest(last.proofread, last.translate).n}}", "7"),
        (
            "{{dyn(latest(last.proofread, last.maintainer)).state}}",
            "Draft",
        ),
        ("{{latest(last.proofread).head}}", "2"),
        // A list gives each of its entries.
        ("{{latest(all.maintainer.filter(m, has(m.state))).n}}", "6"),
        ("{{latest(all.proofread).n}}", "5"),
        ("{{latest(last.translate, all.maintainer).n}}", "7"),
        (
            "{{latest(all.proofread.since(last.translate), last.maintainer).n}}",
            "6",
        ),
    ] {
        assert_eq!(
            fill(&workflow, prompt, &journal, &mut memory),
            expected,
            "{prompt}"
        );
    }
}

/// Several kinds give their points in the order of the journal, report by report, not kind by kind; with no kind, a
/// report or a list of reports gives all its points.
#[test]
fn the_points_of_several_kinds_come_in_the_order_of_the_journal() {
    let workflow = parse(&format!("{TRANSLATION}{POINTS}"));
    let mut journal = Vec::new();
    let mut memory = workflow.memory();
    let follow_up = |text: &str| {
        Point::new(
            "follow_up",
            [("text", Said::from(text)), ("where", "a.rs:1".into())],
        )
    };
    let asks = Point::new("question", [("text", Said::from("Which one?"))]);
    let named = "map(p, p.kind == 'finding' ? p.id : p.kind == 'follow_up' ? p.text : p.kind)";

    push(
        &mut journal,
        report(
            "proofread",
            Done,
            1,
            vec![follow_up("U1"), finding("F1", "low", None)],
        ),
    );
    push(&mut journal, report("translate", Done, 2, vec![]));
    push(
        &mut journal,
        report(
            "proofread",
            Done,
            2,
            vec![finding("F2", "high", None), asks, follow_up("U2")],
        ),
    );

    for (prompt, expected) in [
        (
            format!("{{{{all.proofread.points('finding', 'follow_up').{named}}}}}"),
            r#"["U1","F1","F2","U2"]"#,
        ),
        (
            format!("{{{{last.proofread.points('follow_up', 'finding').{named}}}}}"),
            r#"["F2","U2"]"#,
        ),
        (
            format!("{{{{all.proofread.points().{named}}}}}"),
            r#"["U1","F1","F2","question","U2"]"#,
        ),
        (
            format!("{{{{last.proofread.points().{named}}}}}"),
            r#"["F2","question","U2"]"#,
        ),
        (
            "{{all.translate.points()}}{{all.proofread.since(last.proofread).points()}}".to_owned(),
            "[][]",
        ),
    ] {
        assert_eq!(
            fill(&workflow, &prompt, &journal, &mut memory),
            expected,
            "{prompt}"
        );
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
        ("{{run.earliest}}", "1: run has no key \"earliest\""),
        // Each kind is checked, whatever its place.
        (
            "{{last.proofread.points('question', 'finding')}}",
            "1: no kind of point \"finding\"",
        ),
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
    let mut memory = workflow.memory();

    push(&mut journal, sent("Rename it."));
    assert_eq!(
        fill(&workflow, "Fix it.", &journal, &mut memory),
        format!("Fix it.\n\n{SENT} They said: Rename it.\n")
    );

    push(&mut journal, words());
    assert!(fill(&workflow, "Fix it.", &journal, &mut memory).ends_with("said: Rename it.\n"));

    push(&mut journal, report("code", Done, 1, vec![]));
    assert_eq!(fill(&workflow, "Fix it.", &journal, &mut memory), "Fix it.");

    // With no words too: what the prompt gives is not what a step gave.
    push(&mut journal, sent(""));
    assert_eq!(
        fill(&workflow, "Fix it.", &journal, &mut memory),
        format!("Fix it.\n\n{SENT} They said nothing.\n")
    );
}

/// What flow publishes is the text as its file gives it, and a red report is read as the end of its task.
#[test]
fn flow_adds_nothing_to_the_text_of_a_task_with_no_agent() {
    let workflow = parse(
        &TRANSLATION
            .replacen("next = [{ id = \"T1\", to = \"Proofread\" }]", "next = [{ id = \"T1\", to = \"Publish\" }]\n\n[state.Publish]\ndo = \"publish\"\nnext = [\n  { id = \"P1\", if = \"report.outcome == 'failed'\", to = \"Draft\" },\n  { id = \"P2\", to = \"Published\" },\n]", 1)
            .replacen("[tasks]", "[tasks]\npublish = { forge = \"publish.md\" }", 1),
    );
    let mut memory = workflow.memory();
    let mut journal = Vec::new();
    let text = |journal: &[Entry], memory: &mut Memory, task: &str| {
        let text = "{{ run.subject }}: {{ last.publish.outcome }} {{ previous.task }}";
        let prompt = Prompt::parse(text, &workflow).unwrap_or_else(|problems| panic!("{problems}"));
        let filled = prompt.of(task).fill(&workflow, journal, memory, &run());

        filled.unwrap_or_else(|error| panic!("{error}"))
    };

    push(
        &mut journal,
        What::Restart {
            state: "Publish".to_owned(),
            words: "Rename it.".to_owned(),
        },
    );
    assert_eq!(text(&journal, &mut memory, "publish"), "#12:  ");
    assert!(text(&journal, &mut memory, "translate").contains("They said: Rename it."));

    push(&mut journal, report("publish", Outcome::Failed, 1, vec![]));
    assert_eq!(
        step(&workflow, "Publish", &journal, &mut memory)
            .expect("each guard has a value")
            .1,
        "Draft"
    );
    assert_eq!(
        text(&journal, &mut memory, "translate"),
        "#12: failed publish"
    );

    // The failure of an agent ends nothing.
    push(
        &mut journal,
        report("translate", Outcome::Failed, 1, vec![]),
    );
    assert_eq!(
        text(&journal, &mut memory, "translate"),
        "#12: failed publish"
    );
}

/// `previous` is the report that led the run to its state: none, when the maintainer sent it there.
#[test]
fn previous_is_empty_when_the_maintainer_sent_the_run() {
    let guarded = TRANSLATION.replace(
        "size(wrong) > 0 && size(all.proofread) < 10",
        "previous.task == 'translate'",
    );
    let workflow = parse(&guarded);
    let mut journal = Vec::new();
    let mut memory = workflow.memory();

    push(&mut journal, report("translate", Done, 1, vec![]));
    assert_eq!(
        fill(&workflow, "{{previous.task}}", &journal, &mut memory),
        "translate"
    );

    push(&mut journal, report("proofread", Done, 1, vec![]));
    assert_eq!(
        step(&workflow, "Proofread", &journal, &mut memory)
            .expect("each guard has a value")
            .1,
        "Draft"
    );

    push(
        &mut journal,
        What::Restart {
            state: "Proofread".to_owned(),
            words: String::new(),
        },
    );
    assert!(
        fill(
            &workflow,
            "{{previous.n}}{{previous.task}}.",
            &journal,
            &mut memory
        )
        .starts_with("0.\n\n")
    );

    push(&mut journal, words());
    assert!(
        fill(
            &workflow,
            "{{previous.n}}{{previous.task}}.",
            &journal,
            &mut memory
        )
        .starts_with("0.\n\n")
    );

    push(&mut journal, report("proofread", Done, 2, vec![]));
    assert_eq!(
        step(&workflow, "Proofread", &journal, &mut memory)
            .expect("each guard has a value")
            .1,
        "Published"
    );
    assert_eq!(
        fill(&workflow, "{{previous.task}}", &journal, &mut memory),
        "proofread"
    );
}

/// A prompt can be sent before the first report: `previous` is then empty.
#[test]
fn a_prompt_with_no_report_yet_is_told() {
    let workflow = parse(TRANSLATION);

    assert_eq!(
        fill(
            &workflow,
            "{{all.maintainer}} {{previous.points}} {{previous.task}}.",
            &[],
            &mut workflow.memory()
        ),
        "[] [] ."
    );
}

/// `TRANSLATION`, where `proofread` may ask `advise`, and at `Proofread` a guard tells what `report` and `previous` are.
fn advised() -> Workflow {
    let guarded = TRANSLATION.replace(
        "size(wrong) > 0 && size(all.proofread) < 10",
        "report.task == 'proofread' && previous.task == 'translate'",
    );
    let tasks = guarded.replace(
        r#"proofread = { prompt = "proofread.md", agent = "writer" }"#,
        r#"proofread = { prompt = "proofread.md", agent = "writer", asks = { advise = 2 } }
advise = { prompt = "advise.md", agent = "sage", about = "A choice of words." }"#,
    );

    parse(&format!(
        "{tasks}{POINTS}\n[agents.sage]\ncli = \"claude\"\nmodel = \"opus\"\neffort = \"high\"\n"
    ))
}

/// The answer to a question of an agent is a report of its task, in `last` and `all`, and no step of the run.
#[test]
fn an_answer_is_no_step_of_the_run() {
    let workflow = advised();
    let mut journal = Vec::new();
    let mut memory = workflow.memory();

    push(&mut journal, report("translate", Done, 1, vec![]));
    push(&mut journal, question("proofread", "advise", 1));
    push(
        &mut journal,
        answer(
            report("advise", Done, 1, vec![finding("F1", "low", None)]),
            "writer",
        ),
    );
    assert_eq!(
        fill(
            &workflow,
            "{{previous.task}} {{last.advise.n}} {{size(all.advise)}} {{size(last.advise.points('finding'))}}",
            &journal,
            &mut memory
        ),
        "translate 3 1 1"
    );

    push(&mut journal, report("proofread", Done, 2, vec![]));
    assert_eq!(
        step(&workflow, "Proofread", &journal, &mut memory)
            .expect("each guard has a value")
            .0,
        "T2"
    );
}

/// The prompt "Do it." of `task`, filled.
fn prompt_of(workflow: &Workflow, task: &str, journal: &[Entry], memory: &mut Memory) -> String {
    let prompt = Prompt::parse("Do it.", workflow)
        .expect("a prompt")
        .of(task);

    prompt
        .fill(workflow, journal, memory, &run())
        .unwrap_or_else(|error| panic!("{error}"))
}

/// The prompt of a task that may ask others says each one, what it is for, and how many times are left in its turn.
#[test]
fn the_prompt_of_a_task_that_asks_gives_whom_it_may_ask() {
    let workflow = advised();
    let mut memory = workflow.memory();
    let mut prompt =
        |task: &str, journal: &[Entry]| prompt_of(&workflow, task, journal, &mut memory);
    let colleagues = |left: &str| {
        format!(
            "Do it.\n\nYou may ask these tasks of the workflow while you do yours, when you see fit: report \
             `needs_answer`, with `question` points whose `to` names the task, and stop. Its answer is your next \
             message, and you go on with your task.\n\n- `advise` ({left} in this turn): A choice of words.\n"
        )
    };
    let mut journal = Vec::new();

    push(&mut journal, report("translate", Done, 1, vec![]));
    assert_eq!(prompt("proofread", &journal), colleagues("2 times left"));
    assert_eq!(prompt("translate", &journal), "Do it.");

    push(&mut journal, question("proofread", "advise", 1));
    assert!(!prompt("advise", &journal).contains("You may ask"));

    push(
        &mut journal,
        answer(report("advise", Done, 1, vec![]), "writer"),
    );
    assert_eq!(prompt("proofread", &journal), colleagues("1 time left"));

    push(&mut journal, question("proofread", "advise", 1));
    push(
        &mut journal,
        answer(report("advise", Done, 1, vec![]), "writer"),
    );
    assert_eq!(prompt("proofread", &journal), colleagues("none left"));

    // A new turn of the task.
    push(&mut journal, report("proofread", Done, 2, vec![]));
    assert_eq!(prompt("proofread", &journal), colleagues("2 times left"));

    // The words of the maintainer come first: why the agent is there, then whom it may ask.
    push(
        &mut journal,
        What::Restart {
            state: "Proofread".to_owned(),
            words: "Look again.".to_owned(),
        },
    );

    let sent = prompt("proofread", &journal);
    let said = sent.find("said: Look again.").expect("the words");
    let may = sent.find("You may ask").expect("whom it may ask");

    assert!(said < may, "{sent}");
}

/// The prompt of the task asked says who asks, and the questions: that one only, and until its answer.
#[test]
fn the_prompt_of_a_task_asked_gives_the_questions() {
    let workflow = advised();
    let mut memory = workflow.memory();
    let mut prompt =
        |task: &str, journal: &[Entry]| prompt_of(&workflow, task, journal, &mut memory);
    let mut journal = Vec::new();

    push(
        &mut journal,
        What::Restart {
            state: "Proofread".to_owned(),
            words: "Look again.".to_owned(),
        },
    );
    push(&mut journal, question("proofread", "advise", 1));

    let asked = prompt("advise", &journal);

    assert!(
        asked.starts_with("Do it.\n\nThe agent of the task `proofread` asks you this"),
        "{asked}"
    );
    assert!(asked.contains(r#""to":"advise""#), "{asked}");
    assert!(!asked.contains("Look again."), "{asked}");
    assert!(prompt("translate", &journal).ends_with("said: Look again.\n"));

    // The answer is no end of the task that asked: the words of the send are still for it.
    push(
        &mut journal,
        answer(report("advise", Done, 1, vec![]), "writer"),
    );
    assert!(!prompt("advise", &journal).contains("asks you this"));
    assert!(prompt("proofread", &journal).contains("said: Look again.\n"));

    push(&mut journal, question("proofread", "advise", 1));
    push(&mut journal, words());
    assert!(prompt("advise", &journal).contains("asks you this"));

    // The maintainer sends the run to a state: the question is over.
    push(
        &mut journal,
        What::Restart {
            state: "Proofread".to_owned(),
            words: String::new(),
        },
    );
    assert!(!prompt("advise", &journal).contains("asks you this"));
}
