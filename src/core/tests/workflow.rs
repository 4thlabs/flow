//! Reads workflows, right and wrong.

use flow_core::Workflow;

const NOTE: &str = include_str!("../../../docs/workflow-format.md");

/// A workflow that shares no name with the one of the note.
const TRANSLATION: &str = r#"
first = "Draft"

[let]
wrong = "report.points.filter(p, p.kind == 'finding')"

[state.Draft]
do = "translate"
next = [{ id = "T1", to = "Proofread" }]

[state.Proofread]
do = "proofread"
next = [
  { id = "T2", if = "size(wrong) > 0 && size(reports) < 10", to = "Draft" },
  { id = "T3", to = "Published" },
]

[state.Published]
"#;

/// The example of the note: the first block of TOML in it.
fn example() -> &'static str {
    let (_, rest) = NOTE
        .split_once("```toml\n")
        .expect("the note has an example");
    let (example, _) = rest.split_once("```").expect("the example ends");

    example
}

fn parse(text: &str) -> Workflow {
    Workflow::parse(text).unwrap_or_else(|problems| panic!("{problems}"))
}

/// The problems of `text`, one on each line.
fn problems(text: &str) -> String {
    Workflow::parse(text).expect_err(text).to_string()
}

/// The problems of `TRANSLATION` once `from` is `to`.
fn problems_with(from: &str, to: &str) -> String {
    assert!(TRANSLATION.contains(from), "{from}");

    problems(&TRANSLATION.replacen(from, to, 1))
}

#[test]
fn the_example_of_the_note_is_right() {
    let workflow = parse(example());
    let transitions = workflow.states.values().flat_map(|state| &state.next);

    assert_eq!(workflow.first, "Dev");
    assert_eq!(workflow.lets.len(), 10);
    assert_eq!(workflow.states.len(), 9);
    assert_eq!(transitions.count(), 20);
}

#[test]
fn another_workflow_is_right() {
    let workflow = parse(TRANSLATION);
    let proofread = &workflow.states["Proofread"];
    let guard = proofread.next[0].guard.as_ref().map(|guard| guard.source());

    assert_eq!(proofread.task.as_deref(), Some("proofread"));
    assert_eq!(guard, Some("size(wrong) > 0 && size(reports) < 10"));
    assert_eq!(proofread.next[1].to, "Published");
    assert!(workflow.states["Published"].task.is_none());
}

#[test]
fn a_wrong_key_or_value_is_refused() {
    for (from, to, expected) in [
        ("first = \"Draft\"", "", "1: first is missing"),
        (
            "first",
            "frist",
            "1: first is missing\n2: frist is not a key of flow",
        ),
        (
            "\"Draft\"",
            "1",
            "2: first must be a string that is not blank",
        ),
        (
            "\"translate\"",
            "\" \"",
            "8: state.Draft.do must be a string that is not blank",
        ),
        (
            "to = \"Proofread\"",
            "",
            "9: state.Draft.next[0].to is missing",
        ),
        (
            "id = \"T3\",",
            "",
            "15: state.Proofread.next[1].id is missing",
        ),
        (
            "if =",
            "fi =",
            "14: a line with no `if` must be the last one of `next`\n14: state.Proofread.next[0].fi is not a key of flow",
        ),
        (
            "[{ id = \"T1\", to = \"Proofread\" }]",
            "[]",
            "9: state.Draft.next must not be empty",
        ),
        (
            "[{ id = \"T1\", to = \"Proofread\" }]",
            "\"Proofread\"",
            "9: state.Draft.next must be a list",
        ),
        (
            "do = \"translate\"",
            "",
            "7: state.Draft must have both `do` and `next`, or none of them to end the run",
        ),
    ] {
        assert_eq!(problems_with(from, to), expected, "{from} -> {to}");
    }
}

#[test]
fn a_wrong_transition_is_refused() {
    for (from, to, expected) in [
        (
            "first = \"Draft\"",
            "first = \"Dratf\"",
            "2: the state \"Dratf\" does not exist",
        ),
        (
            "to = \"Proofread\"",
            "to = \"Proof\"",
            "9: the state \"Proof\" does not exist",
        ),
        ("\"T3\"", "\"T1\"", "15: the id \"T1\" is already taken"),
        (
            "\"T3\", to",
            "\"T3\", if = \"true\", to",
            "15: the last line of `next` must have no `if`",
        ),
    ] {
        assert_eq!(problems_with(from, to), expected, "{from} -> {to}");
    }
}

#[test]
fn a_wrong_name_in_an_expression_is_refused() {
    let guard = "size(wrong) > 0 && size(reports) < 10";

    for (expression, expected) in [
        (
            "size(wrogn) > 0",
            "\"wrogn\" is not a let, nor a name that flow gives",
        ),
        (
            "run.head == report.head",
            "\"run\" is not a let, nor a name that flow gives",
        ),
        ("siz(wrong) > 0", "\"siz\" is not a function of CEL"),
        (
            "reports.any(r, true)",
            "\"any\" is not a function of CEL\n14: \"r\" is not a let, nor a name that flow gives",
        ),
        ("report.outcom == 'done'", "a report has no key \"outcom\""),
        (
            "wrong.exists(p, has(p.agian))",
            "a point has no key \"agian\"",
        ),
        (
            "reports[0].points[0].knid == ''",
            "a point has no key \"knid\"",
        ),
        (
            "(size(wrong) == 0 ? [] : wrong).exists(p, p.sev == 'high')",
            "a point has no key \"sev\"",
        ),
        (
            "reports.map(r, r.points).exists(ps, ps.exists(p, p.idd == ''))",
            "a point has no key \"idd\"",
        ),
        (
            "journal.exists(e, e.form == 'maintainer')",
            "an entry of the journal has no key \"form\"",
        ),
        (
            "journal.exists(e, has(e.report) && e.report.n > 1)",
            "a report has no key \"n\"",
        ),
        (
            "report.points.kind == 'finding'",
            "a list has no key \"kind\"",
        ),
        ("wrong", "a guard must give true or false"),
    ] {
        assert_eq!(
            problems_with(guard, expression),
            format!("14: {expected}"),
            "{expression}"
        );
    }
}

#[test]
fn an_expression_that_does_not_compile_is_refused() {
    let problems = problems_with("size(wrong) > 0 &&", "size(wrong > 0 &&");

    assert!(
        problems.starts_with("14: not a CEL expression: "),
        "{problems}"
    );
}

#[test]
fn a_wrong_let_is_refused() {
    for (to, expected) in [
        ("wrong = \"wrong\"", "5: the let \"wrong\" uses itself"),
        (
            "a = \"wrong\"\nwrong = \"[1].filter(x, size(a) == x)\"",
            "5: the let \"a\" uses itself",
        ),
        (
            "report = \"1\"\nwrong = \"[1]\"",
            "5: the let \"report\" has a name that flow gives",
        ),
        (
            "to-fix = \"1\"\nwrong = \"[1]\"",
            "5: the let \"to-fix\" is not a name in CEL",
        ),
        (
            "unused = \"report.hed\"\nwrong = \"[1]\"",
            "5: a report has no key \"hed\"",
        ),
    ] {
        let from = "wrong = \"report.points.filter(p, p.kind == 'finding')\"";

        assert_eq!(problems_with(from, to), expected, "{to}");
    }
}

#[test]
fn the_variable_of_a_loop_hides_a_let() {
    let text = TRANSLATION.replace(
        "size(wrong) > 0",
        "reports.exists(wrong, wrong.task == 'x')",
    );

    parse(&text);
}

#[test]
fn every_problem_is_given_in_the_order_of_the_lines() {
    let text = TRANSLATION
        .replace("p.kind", "p.knid")
        .replace("to = \"Proofread\"", "to = \"Proof\"")
        .replace("size(reports)", "size(report.head) + siz(1)");

    assert_eq!(
        problems(&text),
        "5: a point has no key \"knid\"\n\
         9: the state \"Proof\" does not exist\n\
         14: \"siz\" is not a function of CEL"
    );
}

#[test]
fn a_file_that_is_not_toml_gives_only_that() {
    let problems = problems_with("[state.Draft]", "[state.Draft");

    assert!(problems.starts_with("7: "), "{problems}");
    assert!(!problems.contains("is missing"), "{problems}");
}
