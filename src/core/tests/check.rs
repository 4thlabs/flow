//! Checks the reports that end a task: the rules of flow, then the checks of the workflow.

use flow_api::{Outcome, Point, Report, Said};
use flow_core::journal::{Entry, What};
use flow_core::{CheckError, Workflow, check};
use workflows::{POINTS, TRANSLATION, parse};

#[path = "fixtures/workflows.rs"]
mod workflows;

const HEAD: &str = "3e03c9e42718473aa607252aab95aa4533f4c428";

/// The rules of a finding of `POINTS`: a `high` has a `detail`, and an id is new. They read the point, and the reports
/// before it.
const WITH_CHECKS: &str = r#"
[points.finding.check]
"a `high` has a `detail`" = "point.severity != 'high' || has(point.detail)"
"its id is new" = "!all.proofread.exists(r, r.points('finding').exists(q, q.id == point.id))"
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

/// A finding of `POINTS`, with `more` keys.
fn finding_with<'a>(
    id: &'a str,
    severity: &'a str,
    more: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Point {
    let keys = [
        ("text", "x"),
        ("id", id),
        ("severity", severity),
        ("where", "a.rs:1"),
    ];
    let keys = keys
        .into_iter()
        .chain(more)
        .map(|(key, text)| (key, Said::from(text)));

    Point::new("finding", keys)
}

fn finding(id: &str, severity: &str, again: Option<&str>) -> Point {
    finding_with(id, severity, again.map(|again| ("again", again)))
}

fn question() -> Point {
    let keys = [
        ("text", Said::from("x")),
        ("options", Said::Texts(vec!["a".to_owned()])),
    ];

    Point::new("question", keys)
}

/// The journal: the high `H1` and the low `L1`, then the high `H2` in a report that failed.
fn journal() -> Vec<Entry> {
    let mut journal = Vec::new();

    for (outcome, points) in [
        (
            Outcome::Done,
            vec![finding("H1", "high", None), finding("L1", "low", None)],
        ),
        (Outcome::Failed, vec![finding("H2", "high", None)]),
    ] {
        let report = self::report(outcome, points);

        journal.push(Entry {
            n: journal.len() as i64 + 1,
            from: "writer".to_owned(),
            at: None,
            what: What::Report {
                report,
                answers: None,
            },
        });
    }

    journal
}

/// The problems of `report`, for the task `proofread` of `workflow`, after `journal()`.
fn problems_in(workflow: &Workflow, report: &Report) -> String {
    match check(
        report,
        "proofread",
        HEAD,
        &journal(),
        &mut workflow.memory(),
        workflow,
    ) {
        Ok(_) => String::new(),
        Err(CheckError::Refused(refused)) => refused.to_string(),
        Err(CheckError::Value(error)) => panic!("{error}"),
    }
}

/// The problems of `report` for `TRANSLATION` with `POINTS`, which has no check.
fn problems(report: &Report) -> String {
    problems_in(&parse(&format!("{TRANSLATION}{POINTS}")), report)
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

/// `again`, `root` and the ids of findings are the matter of the workflow.
#[test]
fn a_workflow_with_no_check_takes_any_finding() {
    let rooted = finding_with("L2", "low", [("root", "r"), ("again", "nope")]);

    for points in [
        vec![finding("H1", "high", None)],
        vec![finding("F1", "low", Some("H1"))],
        vec![finding("F1", "high", Some("nope"))],
        // Two points with one id: it is a text here, not of the form `id`.
        vec![finding("F1", "low", None), finding("F1", "high", None)],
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
            "a `question` point needs the outcome \"needs_decision\" or \"needs_answer\"",
        ),
        (
            Outcome::Done,
            vec![Point::new("fnding", [("text", Said::from("x"))])],
            "point 1: no kind \"fnding\", as the kinds are finding, follow_up, question",
        ),
        (
            Outcome::Done,
            vec![
                finding_with("F1", "medium", [("family", "f")]),
                Point::new("finding", [("id", Said::Texts(Vec::new()))]),
            ],
            "point 1, a finding: no key \"family\"\n\
             point 1, a finding: \"severity\" is one of high | low\n\
             point 2, a finding: \"id\" is a text, not a list\n\
             point 2, a finding: \"severity\" is left out\n\
             point 2, a finding: \"text\" is left out\n\
             point 2, a finding: \"where\" is left out",
        ),
        (
            Outcome::NeedsDecision,
            vec![Point::new(
                "question",
                [("text", Said::from("x")), ("options", Said::from("a"))],
            )],
            "point 1, a question: \"options\" is a list of texts",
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
             a `question` point needs the outcome \"needs_decision\" or \"needs_answer\""
        )
    );
}

/// `point` is a point of the report that comes, and `all.proofread` has the reports before it: `H2` failed, and is in
/// none.
#[test]
fn the_checks_of_the_workflow_refuse_a_report() {
    let workflow = parse(&format!("{TRANSLATION}{POINTS}{WITH_CHECKS}"));
    let detailed = finding_with("H3", "high", [("detail", "x")]);

    for (outcome, points, expected) in [
        (Outcome::Done, vec![detailed.clone()], ""),
        (Outcome::Done, vec![finding("L2", "low", None)], ""),
        (Outcome::Done, vec![finding("H2", "low", None)], ""),
        (
            Outcome::NothingToDo,
            vec![finding("H3", "high", None)],
            "point 1, a finding: a `high` has a `detail`",
        ),
        // No guard reads a report that asks or fails: it is not checked, and the agent can always ask.
        (
            Outcome::NeedsDecision,
            vec![question(), finding("H3", "high", None)],
            "",
        ),
        (Outcome::Failed, vec![finding("H3", "high", None)], ""),
        (
            Outcome::Done,
            vec![finding("L1", "low", None)],
            "point 1, a finding: its id is new",
        ),
        // With those of flow, in the order of the points, then of the messages.
        (
            Outcome::Done,
            vec![
                question(),
                finding("H1", "high", None),
                finding("L3", "low", None),
            ],
            "a `question` point needs the outcome \"needs_decision\" or \"needs_answer\"\n\
             point 2, a finding: a `high` has a `detail`\n\
             point 2, a finding: its id is new",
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
    let rule = "\n[points.finding.check]\n\"a `detail` is said\" = \"point.detail != ''\"\n";
    let workflow = parse(&format!("{TRANSLATION}{POINTS}{rule}"));
    let report = report(Outcome::Done, vec![finding("F1", "low", None)]);
    let checked = check(
        &report,
        "proofread",
        HEAD,
        &journal(),
        &mut workflow.memory(),
        &workflow,
    );

    let Err(CheckError::Value(error)) = checked else {
        panic!("{checked:?}");
    };
    let error = error.to_string();

    assert!(
        error.starts_with("`point.detail != ''` has no value: "),
        "{error}"
    );

    // What another rule finds comes first, for the agent to mend it.
    let both = parse(&format!(
        "{TRANSLATION}{POINTS}{rule}\"a `high` has a `detail`\" = \"point.severity != 'high' || has(point.detail)\"\n"
    ));
    let high = self::report(Outcome::Done, vec![finding("H3", "high", None)]);

    assert_eq!(
        problems_in(&both, &high),
        "point 1, a finding: a `high` has a `detail`"
    );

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

/// `TRANSLATION` with `POINTS`, where the `id` of a finding is of the form `id`, and `more` after them.
fn with_ids(more: &str) -> Workflow {
    let points = POINTS.replace("keys.id = \"text:", "keys.id = \"id:");

    parse(&format!("{TRANSLATION}{points}{more}"))
}

/// A finding of `POINTS` that leaves its `id` out, for flow to give it.
fn new_finding(severity: &str) -> Point {
    let mut point = finding("x", severity, None);

    point.keys.remove("id");
    point
}

/// A key of the form `id` names one point of its kind in a report.
#[test]
fn two_points_of_a_kind_have_two_ids() {
    let workflow = with_ids("");
    let twice = report(
        Outcome::Done,
        vec![
            finding("H1", "low", None),
            finding("L1", "low", None),
            finding("H1", "high", None),
        ],
    );

    assert_eq!(
        problems_in(&workflow, &twice),
        "point 3, a finding \"H1\": \"id\" is the id of another finding"
    );

    // A report that asks reaches the maintainer as it is.
    let asks = report(
        Outcome::NeedsDecision,
        vec![
            question(),
            finding("H1", "low", None),
            finding("H1", "high", None),
        ],
    );

    assert_eq!(problems_in(&workflow, &asks), "");
}

/// `TRANSLATION` with `POINTS`, where `proofread` may ask `advise` once in each of its turns.
fn asking() -> Workflow {
    let tasks = TRANSLATION.replace(
        r#"proofread = { prompt = "proofread.md", agent = "writer" }"#,
        r#"proofread = { prompt = "proofread.md", agent = "writer", asks = { advise = 1 } }
advise = { prompt = "advise.md", agent = "sage" }"#,
    );

    parse(&format!(
        "{tasks}{POINTS}\n[agents.sage]\ncli = \"claude\"\nmodel = \"opus\"\neffort = \"high\"\n"
    ))
}

/// A question to the task `to`.
fn question_to(to: &str) -> Point {
    let mut question = question();

    question.keys.insert("to".to_owned(), to.into());
    question
}

/// Adds `report` to `journal`, as the answer to the agent `answers` when there is one.
fn add(journal: &mut Vec<Entry>, report: Report, answers: Option<&str>) {
    journal.push(Entry {
        n: journal.len() as i64 + 1,
        from: "writer".to_owned(),
        at: None,
        what: What::Report {
            report,
            answers: answers.map(str::to_owned),
        },
    });
}

#[test]
fn a_question_goes_to_the_maintainer_or_to_a_task_that_may_be_asked() {
    let workflow = asking();
    let problems = |outcome, points: Vec<Point>| {
        let report = report(outcome, points);

        match check(
            &report,
            "proofread",
            HEAD,
            &[],
            &mut workflow.memory(),
            &workflow,
        ) {
            Ok(_) => String::new(),
            Err(error) => error.to_string(),
        }
    };

    for (outcome, points, expected) in [
        (Outcome::NeedsAnswer, vec![question_to("advise")], ""),
        (
            Outcome::NeedsAnswer,
            vec![question_to("advise"), question_to("advise")],
            "",
        ),
        (
            Outcome::NeedsDecision,
            vec![question(), question_to("advise")],
            "a question to the maintainer has no `to`: the outcome \"needs_answer\" asks another task",
        ),
        (
            Outcome::NeedsAnswer,
            vec![question_to("advise"), question()],
            "each question of a report \"needs_answer\" names with `to` the task that answers it",
        ),
        (
            Outcome::NeedsAnswer,
            vec![question_to("advise"), question_to("translate")],
            "the questions of a report \"needs_answer\" are all for one task",
        ),
        (
            Outcome::NeedsAnswer,
            vec![question_to("translate")],
            "proofread cannot ask \"translate\": it may ask advise",
        ),
        (
            Outcome::NeedsAnswer,
            Vec::new(),
            "outcome is \"needs_answer\", with no `question` point",
        ),
        (
            Outcome::Done,
            vec![question_to("advise")],
            "a `question` point needs the outcome \"needs_decision\" or \"needs_answer\"",
        ),
    ] {
        assert_eq!(problems(outcome, points.clone()), expected, "{points:?}");
    }
}

/// A task asks another one as many times as it may in each of its turns, and a task that is asked asks nobody.
#[test]
fn a_task_asks_another_one_as_many_times_as_it_may() {
    let workflow = asking();
    let asks = report(Outcome::NeedsAnswer, vec![question_to("advise")]);
    let answer = Report {
        task: "advise".to_owned(),
        ..report(Outcome::Done, Vec::new())
    };
    let mut journal = Vec::new();
    let mut memory = workflow.memory();

    check(&asks, "proofread", HEAD, &journal, &mut memory, &workflow).expect("it may ask once");
    add(&mut journal, asks.clone(), None);
    add(&mut journal, answer, Some("writer"));

    let refused =
        check(&asks, "proofread", HEAD, &journal, &mut memory, &workflow).expect_err("once only");

    assert_eq!(
        refused.to_string(),
        "proofread has asked advise 1 times in this turn, which is the most: go on with what you have, or ask the \
         maintainer, with the outcome \"needs_decision\""
    );

    // The count starts again with the next turn of the task, and when the maintainer sends the run to a state.
    let mut ended = journal.clone();

    add(&mut ended, report(Outcome::Done, Vec::new()), None);
    check(
        &asks,
        "proofread",
        HEAD,
        &ended,
        &mut workflow.memory(),
        &workflow,
    )
    .expect("a new turn");

    journal.push(Entry {
        n: journal.len() as i64 + 1,
        from: "maintainer".to_owned(),
        at: None,
        what: What::Restart {
            state: "Proofread".to_owned(),
            words: String::new(),
        },
    });
    check(&asks, "proofread", HEAD, &journal, &mut memory, &workflow).expect("a send");

    // The one that is asked answers, or asks the maintainer.
    let back = Report {
        task: "advise".to_owned(),
        ..report(Outcome::NeedsAnswer, vec![question_to("proofread")])
    };
    let refused = check(
        &back,
        "advise",
        HEAD,
        &[],
        &mut workflow.memory(),
        &workflow,
    )
    .expect_err("it asks nobody");

    assert_eq!(
        refused.to_string(),
        "advise cannot ask \"proofread\": it may ask no task: ask the maintainer, with the outcome \"needs_decision\""
    );
}

/// The journal of `entries`, each a report with its outcome and its points.
fn journal_of(entries: Vec<(Outcome, Vec<Point>)>) -> Vec<Entry> {
    let mut journal = Vec::new();

    for (outcome, points) in entries {
        add(&mut journal, report(outcome, points), None);
    }

    journal
}

/// A new point takes the prefix of its kind and the number after every id of that form in the memory, and in the
/// points before it: not in a report that asked or failed, whose ids flow did not check. An id that is not of that
/// form counts for nothing.
#[test]
fn flow_gives_the_id_of_a_new_point() {
    let workflow = with_ids("");
    let journal = journal_of(vec![
        (
            Outcome::Done,
            vec![finding("F2", "low", None), finding("F9x", "low", None)],
        ),
        (
            Outcome::NeedsDecision,
            vec![question(), finding("F5", "low", None)],
        ),
        (Outcome::Failed, vec![finding("F7", "low", None)]),
        (
            Outcome::NothingToDo,
            vec![finding("G40", "low", None), finding("F", "low", None)],
        ),
    ]);
    let points = vec![
        new_finding("low"),
        finding("F2", "low", None),
        new_finding("high"),
        // A follow-up has no `id`.
        Point::new(
            "follow_up",
            [("text", Said::from("x")), ("where", Said::from("a.rs:1"))],
        ),
    ];
    let checked = check(
        &report(Outcome::Done, points),
        "proofread",
        HEAD,
        &journal,
        &mut workflow.memory(),
        &workflow,
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let ids: Vec<(usize, &str)> = checked
        .given
        .iter()
        .map(|given| (given.point, given.id.as_str()))
        .collect();
    let kept: Vec<Option<&str>> = checked
        .report
        .points
        .iter()
        .map(|point| point.text("id"))
        .collect();

    assert_eq!(ids, [(0, "F3"), (2, "F4")]);
    assert_eq!(kept, [Some("F3"), Some("F2"), Some("F4"), None]);

    // A report that asks is kept as the agent gave it, and the one that ends the task has the ids.
    let asks = report(Outcome::NeedsDecision, vec![question(), new_finding("low")]);
    let checked = check(
        &asks,
        "proofread",
        HEAD,
        &journal,
        &mut workflow.memory(),
        &workflow,
    )
    .unwrap_or_else(|error| panic!("{error}"));

    assert_eq!(checked.report, asks);
    assert_eq!(checked.given, []);

    let mut journal = journal;

    add(&mut journal, checked.report, None);

    let checked = check(
        &report(Outcome::Done, vec![new_finding("low")]),
        "proofread",
        HEAD,
        &journal,
        &mut workflow.memory(),
        &workflow,
    )
    .unwrap_or_else(|error| panic!("{error}"));

    assert_eq!(checked.report.points[0].text("id"), Some("F3"));
}

/// An id that an agent wrote in a report that asks, which flow keeps as it is, takes no number from the run.
#[test]
fn an_id_of_a_report_that_asks_takes_no_number() {
    let workflow = with_ids("");
    let journal = journal_of(vec![(
        Outcome::NeedsDecision,
        vec![question(), finding(&format!("F{}", u64::MAX), "low", None)],
    )]);
    let checked = check(
        &report(Outcome::Done, vec![new_finding("low")]),
        "proofread",
        HEAD,
        &journal,
        &mut workflow.memory(),
        &workflow,
    )
    .unwrap_or_else(|error| panic!("{error}"));

    assert_eq!(checked.report.points[0].text("id"), Some("F1"));
}

/// With no number left after the greatest one, a new point has a problem, rather than an id that a point has.
#[test]
fn a_new_point_with_no_number_left_is_refused() {
    let workflow = with_ids("");
    let journal = journal_of(vec![(
        Outcome::Done,
        vec![finding(&format!("F{}", u64::MAX), "low", None)],
    )]);
    let refused = check(
        &report(
            Outcome::Done,
            vec![finding("F1", "low", None), new_finding("low")],
        ),
        "proofread",
        HEAD,
        &journal,
        &mut workflow.memory(),
        &workflow,
    )
    .expect_err("no number left");

    assert_eq!(
        refused.to_string(),
        "point 1, a finding \"F1\": no finding has the id \"F1\": leave `id` out for a new one, and flow gives it\n\
         point 2, a finding: no number is left for a new finding"
    );
}

/// An id that a point gives is that of a point of its kind that a guard reads: not of a report that asked or failed.
#[test]
fn an_id_given_names_a_point_of_its_kind() {
    let workflow = with_ids("");
    let journal = journal_of(vec![
        (Outcome::Done, vec![finding("F1", "low", None)]),
        (
            Outcome::NeedsDecision,
            vec![question(), finding("F2", "low", None)],
        ),
    ]);
    let points = vec![
        finding("F1", "low", None),
        finding("F2", "low", None),
        finding("F01", "low", None),
    ];
    let refused = check(
        &report(Outcome::Done, points),
        "proofread",
        HEAD,
        &journal,
        &mut workflow.memory(),
        &workflow,
    )
    .expect_err("unknown ids");

    assert_eq!(
        refused.to_string(),
        "point 2, a finding \"F2\": no finding has the id \"F2\": leave `id` out for a new one, and flow gives it\n\
         point 3, a finding \"F01\": no finding has the id \"F01\": leave `id` out for a new one, and flow gives it"
    );

    // A report that asks is not checked so: an agent can always ask.
    let asks = report(
        Outcome::NeedsDecision,
        vec![question(), finding("F3", "low", None)],
    );
    let checked = check(
        &asks,
        "proofread",
        HEAD,
        &journal,
        &mut workflow.memory(),
        &workflow,
    );

    assert!(checked.is_ok(), "{checked:?}");
}

/// The rules of a kind read the report with its ids: `point.id` is there, even for a point that left it out.
#[test]
fn a_rule_reads_the_id_that_flow_gave() {
    let rule = "\n[points.finding.check]\n\"its id is new\" = \"point.id == 'F2'\"\n";
    let workflow = with_ids(rule);
    let journal = journal_of(vec![(Outcome::Done, vec![finding("F1", "low", None)])]);
    let checked = check(
        &report(Outcome::Done, vec![new_finding("low")]),
        "proofread",
        HEAD,
        &journal,
        &mut workflow.memory(),
        &workflow,
    );

    assert!(checked.is_ok(), "{checked:?}");

    let refused = check(
        &report(Outcome::Done, vec![finding("F1", "low", None)]),
        "proofread",
        HEAD,
        &journal,
        &mut workflow.memory(),
        &workflow,
    )
    .expect_err("an old id");

    assert_eq!(
        refused.to_string(),
        "point 1, a finding \"F1\": its id is new"
    );
}

/// A problem names a point as the agent wrote it: a new one by its place alone, as the id that flow gave it for the
/// check is one that the agent could not write back, and one found again by the id that the agent gave.
#[test]
fn a_problem_names_a_point_as_the_agent_wrote_it() {
    let rule = "\n[points.finding.check]\n\"a `high` has a `detail`\" = \"point.severity != 'high' || has(point.detail)\"\n";
    let workflow = with_ids(rule);
    let journal = journal_of(vec![(Outcome::Done, vec![finding("F1", "low", None)])]);
    let refused = check(
        &report(
            Outcome::Done,
            vec![new_finding("high"), finding("F1", "high", None)],
        ),
        "proofread",
        HEAD,
        &journal,
        &mut workflow.memory(),
        &workflow,
    )
    .expect_err("two highs with no detail");

    assert_eq!(
        refused.to_string(),
        "point 1, a finding: a `high` has a `detail`\npoint 2, a finding \"F1\": a `high` has a `detail`"
    );
}

/// A `reply`, with its own `id`, that names the finding that it fixes and maybe others.
const REPLY: &str = r#"
[points.reply]
about = "What was done."
keys.id = "id: Its name."
keys.fixes = "ref finding: The finding that it fixes."
keys.also = "refs finding?: Other findings that it fixes."
"#;

/// A reply with `keys`.
fn reply<'a>(keys: impl IntoIterator<Item = (&'a str, Said)>) -> Point {
    Point::new("reply", keys)
}

/// The problems of `report` for `TRANSLATION` with findings and replies that have ids, and `rules`, after `journal`.
fn named_in(rules: &str, journal: &[Entry], report: &Report) -> String {
    let workflow = with_ids(&format!("{REPLY}{rules}"));

    match check(
        report,
        "proofread",
        HEAD,
        journal,
        &mut workflow.memory(),
        &workflow,
    ) {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    }
}

/// Each value of a `ref` or a `refs` is the id of a point of its kind in the memory before the report: not of another
/// kind, nor a new point of the report. The refusal gives the ids that exist.
#[test]
fn a_key_names_a_point_that_exists() {
    let journal = journal_of(vec![
        (
            Outcome::Done,
            vec![
                finding("F1", "low", None),
                finding("F2", "high", None),
                reply([("id", Said::from("R1")), ("fixes", Said::from("F1"))]),
            ],
        ),
        (
            Outcome::NeedsDecision,
            vec![question(), finding("F3", "low", None)],
        ),
    ]);
    let fixes = |id: &str| reply([("fixes", Said::from(id))]);
    let also = |ids: &[&str]| {
        let ids = ids.iter().map(|id| (*id).to_owned()).collect();

        reply([("fixes", Said::from("F1")), ("also", Said::Texts(ids))])
    };

    for (points, expected) in [
        (
            vec![fixes("F2"), also(&["F1", "F2"]), also(&[])],
            String::new(),
        ),
        (
            vec![fixes("F01")],
            "point 1, a reply: \"fixes\" names no finding \"F01\", as their ids are F1, F2"
                .to_owned(),
        ),
        // Of another kind, of a report that asked, or new in this report.
        (
            vec![new_finding("low"), fixes("R1"), fixes("F3"), fixes("F4")],
            [
                "point 2, a reply: \"fixes\" names no finding \"R1\", as their ids are F1, F2",
                "point 3, a reply: \"fixes\" names no finding \"F3\", as their ids are F1, F2",
                "point 4, a reply: \"fixes\" names no finding \"F4\", as their ids are F1, F2",
            ]
            .join("\n"),
        ),
        // A list gives a problem for each value that names nothing.
        (
            vec![also(&["F2", "F7", "F8"])],
            [
                "point 1, a reply: \"also\" names no finding \"F7\", as their ids are F1, F2",
                "point 1, a reply: \"also\" names no finding \"F8\", as their ids are F1, F2",
            ]
            .join("\n"),
        ),
    ] {
        assert_eq!(
            named_in("", &journal, &report(Outcome::Done, points.clone())),
            expected,
            "{points:?}"
        );
    }

    // A value of the other shape is a problem of its form only.
    let listed = reply([("fixes", Said::Texts(vec!["F9".to_owned()]))]);
    let alone = reply([("fixes", Said::from("F1")), ("also", Said::from("F9"))]);

    assert_eq!(
        named_in("", &journal, &report(Outcome::Done, vec![listed, alone])),
        "point 1, a reply: \"fixes\" is a text, not a list\n\
         point 2, a reply: \"also\" is a list of texts"
    );

    // With no finding yet, there is none to name.
    assert_eq!(
        named_in("", &[], &report(Outcome::Done, vec![fixes("F1")])),
        "point 1, a reply: \"fixes\" names no finding \"F1\", as there is none"
    );

    // A report that asks is kept as the agent gave it.
    let asks = report(Outcome::NeedsDecision, vec![question(), fixes("F9")]);

    assert_eq!(named_in("", &[], &asks), "");
}

/// A rule reads a `ref` as a text, and a `refs` as a list.
#[test]
fn a_rule_reads_a_key_that_names_a_point() {
    let rules = r#"
[points.reply.check]
"it fixes a high finding" = "all.proofread.exists(r, r.points('finding').exists(f, f.id == point.fixes && f.severity == 'high'))"
"it fixes one at most more" = "!has(point.also) || size(point.also) < 2"
"#;
    let journal = journal_of(vec![(
        Outcome::Done,
        vec![finding("F1", "low", None), finding("F2", "high", None)],
    )]);
    let reply = |fixes: &str, also: &[&str]| {
        let also = also.iter().map(|id| (*id).to_owned()).collect();

        reply([("fixes", Said::from(fixes)), ("also", Said::Texts(also))])
    };

    assert_eq!(
        named_in(
            rules,
            &journal,
            &report(Outcome::Done, vec![reply("F2", &["F1"])])
        ),
        ""
    );
    assert_eq!(
        named_in(
            rules,
            &journal,
            &report(Outcome::Done, vec![reply("F1", &["F1", "F2"])])
        ),
        "point 1, a reply: it fixes a high finding\npoint 1, a reply: it fixes one at most more"
    );
}
