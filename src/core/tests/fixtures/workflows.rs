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

pub fn parse(text: &str) -> Workflow {
    Workflow::parse(text).unwrap_or_else(|problems| panic!("{problems}"))
}
