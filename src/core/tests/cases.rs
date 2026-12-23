//! Goes through the cases of each workflow, given in its `cases.toml`: the transition that each takes, and what its
//! `let` give.
//!
//! ```bash
//! cargo test -p flow-core --test cases
//! ```
//!
//! - `FLOW_WORKFLOWS=<folder>` reads the workflows of another folder than `workflows/`;
//! - `FLOW_WORKFLOW=ultra` takes one workflow only.

use cases::{Cases, folders};
use flow_core::Workflow;
use flow_core::workflow::Loaded;

#[path = "fixtures/cases.rs"]
#[expect(dead_code, reason = "the cases need not what the simulation reads")]
mod cases;
#[path = "fixtures/reports.rs"]
#[expect(dead_code, reason = "the cases make no step of a run")]
mod made_up;

/// A small workflow, for the cases that the tests write.
const WRITE: &str = r#"description = "Writes."
first = "Write"

[let]
wrong = "report.points('finding')"

[state.Write]
do = "write"
next = [
  { id = "W1", if = "size(wrong) > 0", to = "Write" },
  { id = "W2", to = "End" },
]

[state.End]

[agents.writer]
cli = "claude"
model = "opus"
effort = "high"

[tasks]
write = { prompt = "write.md", agent = "writer" }

[points.finding]
about = "Something to fix."
keys = { id = "text: Its name.", severity = "high | low: How much it weighs.", again = "text?: An earlier id." }
"#;

#[test]
fn each_workflow_takes_its_cases() {
    let mut wrong = Vec::new();

    for (name, folder) in folders() {
        let loaded = Loaded::open(&folder).unwrap_or_else(|error| panic!("{error}"));

        wrong.extend(Cases::open(&folder).wrong(&name, &loaded.workflow));
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_wrong_case_is_told() {
    let cases = r#"
[[case]]
state = "Write"
journal = [{ task = "write", points = [{ kind = "finding", id = "F1", severity = "low" }] }]
expect = "W1"

[[case]]
state = "Write"
journal = [{ task = "write" }]
expect = "W1"

[[case]]
state = "Draft"
journal = []
expect = "W1"

[[case]]
state = "Write"
journal = [{ task = "write", says = "x" }]
expect = "W2"

[[case]]
state = "Write"
journal = [{ task = "write", points = [{ kind = "finding", id = "F1", sevrity = "low" }] }]
expect = "W1"

[[value]]
of = "last.write.points('finding')"
journal = [{ task = "write", points = [{ kind = "finding", id = "F1", severity = "high" }] }]
has = ["F2"]
lacks = ["F1"]

# The words that flow adds after the prompt are not the value.
[[value]]
of = "last.write.points('finding')"
journal = [{ sent = "Write", says = "F3" }]
has = ["F3"]

# The workflow has no check.
[[report]]
journal = []
report = { task = "write", points = [{ kind = "finding", id = "F1", severity = "high", again = "F0" }] }
refused = ["F1 has again"]
"#;
    let workflow = Workflow::parse(WRITE).unwrap_or_else(|problems| panic!("{problems}"));
    let cases = Cases::parse(cases).unwrap_or_else(|error| panic!("{error}"));
    let wrong = cases.wrong("small", &workflow);

    assert_eq!(wrong.len(), 8, "{}", wrong.join("\n"));
    assert_eq!(wrong[0], "small, case 2 at Write: takes W2, not W1");
    assert_eq!(wrong[1], "small, case 3 at Draft: no such state");
    assert!(
        wrong[2].starts_with("small, case 4 at Write: an entry is a report of `task`"),
        "{}",
        wrong[2]
    );
    assert_eq!(
        wrong[3],
        "small, case 5 at Write: point 1, a finding: no key \"sevrity\""
    );
    assert!(
        wrong[4].starts_with("small, value 1 of last.write.points('finding'): no F2 in "),
        "{}",
        wrong[4]
    );
    assert!(
        wrong[5].starts_with("small, value 1 of last.write.points('finding'): F1 in "),
        "{}",
        wrong[5]
    );
    assert_eq!(
        wrong[6],
        "small, value 2 of last.write.points('finding'): no F3 in []"
    );
    assert_eq!(
        wrong[7],
        "small, report 1: refused with [], not [\"F1 has again\"]"
    );
}

#[test]
fn a_workflow_with_no_cases_has_the_defaults() {
    let folder = tempfile::tempdir().expect("a folder");
    let cases = Cases::open(folder.path());

    assert_eq!(cases.most, 100);
    assert_eq!(cases.stuck, None);
    assert!(
        cases
            .wrong("small", &Workflow::parse(WRITE).expect("a workflow"))
            .is_empty()
    );
}

#[test]
fn a_case_gives_the_answer_to_an_agent() {
    let workflow = r#"description = "Writes, with checks."
first = "Write"

[state.Write]
do = "write"
next = [
  { id = "W1", if = "size(all.check) > 0 && last.check.head == '2'", to = "End" },
  { id = "W2", to = "Write" },
]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }
reader = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer", asks = { check = 1 } }
check = { prompt = "check.md", agent = "reader" }
"#;
    let cases = r#"
# The answer is in the memory, as a report of its task.
[[case]]
state = "Write"
journal = [{ task = "check", head = 2, answers = "writer" }, { task = "write", head = 2 }]
expect = "W1"

[[case]]
state = "Write"
journal = [{ task = "check", head = 2, answers = "write" }, { task = "write", head = 2 }]
expect = "W1"

[[case]]
state = "Write"
journal = [{ task = "check", head = 2, answers = "reader" }, { task = "write", head = 2 }]
expect = "W1"

[[case]]
state = "Write"
journal = [{ task = "check", outcome = "needs_decision", answers = "writer" }]
expect = "W2"

[[case]]
state = "Write"
journal = [{ answers = "writer" }]
expect = "W2"
"#;
    let workflow = Workflow::parse(workflow).unwrap_or_else(|problems| panic!("{problems}"));
    let cases = Cases::parse(cases).unwrap_or_else(|error| panic!("{error}"));
    let wrong = cases.wrong("small", &workflow);

    assert_eq!(wrong.len(), 4, "{}", wrong.join("\n"));
    assert_eq!(
        wrong[0],
        "small, case 2 at Write: `answers` names \"write\", which is the agent of no task that may ask check"
    );
    // The agent of the task asked never asks it.
    assert_eq!(
        wrong[1],
        "small, case 3 at Write: `answers` names \"reader\", which is the agent of no task that may ask check"
    );
    assert_eq!(
        wrong[2],
        "small, case 4 at Write: a report that `answers` is `done` or `nothing_to_do`"
    );
    assert!(
        wrong[3].starts_with("small, case 5 at Write: an entry is a report of `task`"),
        "{}",
        wrong[3]
    );
}

/// In a journal, an id that the case writes is taken as it is, and one left out is the one that flow would give. The
/// report of a `[[report]]` has its ids given and checked first, as flow does.
#[test]
fn a_case_has_the_ids_that_flow_gives() {
    let workflow = WRITE.replace("id = \"text: Its name.\"", "id = \"id: Its name.\"")
        + "\n[points.finding.check]\n\"its id is new\" = \"point.id == 'F8'\"\n";
    let cases = r#"
[[value]]
of = "last.write.points('finding').map(p, p.id)"
journal = [
  { task = "write", points = [{ kind = "finding", id = "F7" }] },
  { task = "write", points = [{ kind = "finding" }, { kind = "finding", id = "F01" }] },
]
has = ["F8", "F01"]

[[report]]
journal = [{ task = "write", points = [{ kind = "finding", id = "F7" }] }]
report = { task = "write", points = [{ kind = "finding" }] }

[[report]]
journal = [{ task = "write", points = [{ kind = "finding", id = "F7" }] }]
report = { task = "write", points = [{ kind = "finding", id = "F7" }] }
refused = ["point 1, a finding \"F7\": its id is new"]

[[report]]
journal = []
report = { task = "write", points = [{ kind = "finding", id = "F1" }] }

# A new point is named by its place alone, not by the id that flow gives it.
[[report]]
journal = [{ task = "write", points = [{ kind = "finding", id = "F8" }] }]
report = { task = "write", points = [{ kind = "finding" }] }
refused = ["point 1, a finding: its id is new"]
"#;
    let workflow = Workflow::parse(&workflow).unwrap_or_else(|problems| panic!("{problems}"));
    let cases = Cases::parse(cases).unwrap_or_else(|error| panic!("{error}"));
    let wrong = cases.wrong("small", &workflow);

    assert_eq!(
        wrong,
        [
            "small, report 3: point 1, a finding \"F1\": no finding has the id \"F1\": leave `id` out for a new one, \
             and flow gives it"
        ]
    );
}

/// In a journal, a `ref` or a `refs` names a point of an entry before it, with the ids that flow gave, and the case
/// writes a `ref` that is required. A `refs` that is required and left out is `[]`. The report of a `[[report]]` is
/// checked so too.
#[test]
fn a_case_names_points_that_exist() {
    let workflow = WRITE.replace("id = \"text: Its name.\"", "id = \"id: Its name.\"")
        + "\n[points.reply]\nabout = \"x\"\nkeys = { fixes = \"ref finding: x\", also = \"refs finding: x\" }\n";
    let cases = r#"
[[value]]
of = "last.write.points('reply').map(p, [p.fixes, p.also])"
journal = [
  { task = "write", points = [{ kind = "finding" }] },
  { task = "write", points = [{ kind = "reply", fixes = "F1" }] },
]
has = ['[["F1",[]]]']

[[value]]
of = "size(all.write)"
journal = [{ task = "write", points = [{ kind = "finding" }, { kind = "reply", fixes = "F1" }] }]
has = ["1"]

[[value]]
of = "size(all.write)"
journal = [{ task = "write", points = [{ kind = "reply" }] }]
has = ["1"]

[[report]]
journal = [{ task = "write", points = [{ kind = "finding" }] }]
report = { task = "write", points = [{ kind = "reply", fixes = "F1", also = ["F1", "F2"] }] }
"#;
    let workflow = Workflow::parse(&workflow).unwrap_or_else(|problems| panic!("{problems}"));
    let cases = Cases::parse(cases).unwrap_or_else(|error| panic!("{error}"));
    let wrong = cases.wrong("small", &workflow);

    assert_eq!(
        wrong,
        [
            "small, value 2 of size(all.write): point 2, a reply: \"fixes\" names no finding \"F1\", as there is none",
            "small, value 3 of size(all.write): point 1, a reply: \"fixes\" is left out",
            "small, report 1: point 1, a reply: \"also\" names no finding \"F2\", as their ids are F1",
        ]
    );
}
