//! The workflows that the tests read.

use flow_core::Workflow;

/// A small workflow of the tests: none of them reads one of `workflows/`.
pub const TRANSLATION: &str = r#"description = "Translates."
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

[agents.writer]
cli = "claude"
model = "opus"
effort = "high"
keep = true

[tasks]
translate = { prompt = "translate.md", agent = "writer" }
proofread = { prompt = "proofread.md", agent = "writer" }
"#;

/// The kinds of points of the tests, to add to a workflow: `finding` and `follow_up`.
pub const POINTS: &str = r#"
[points.finding]
about = "Something to fix."
keys.text = "text: What is wrong."
keys.id = "text: Its name, unique in the report."
keys.severity = "high | low: How much it weighs."
keys.where = "text: A file and its line."
keys.detail = "text?: What shows it."
keys.root = "text?: The fix that would have prevented it."
keys.again = "text?: The id of an earlier finding of the same type."

[points.follow_up]
about = "Something seen outside the task."
keys.text = "text: What was seen."
keys.where = "text: A file and its line."
"#;

pub fn parse(text: &str) -> Workflow {
    Workflow::parse(text).unwrap_or_else(|problems| panic!("{problems}"))
}
