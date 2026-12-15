//! The workflows that the tests read.

use flow_core::Workflow;

/// The folder of the workflow `ultra`.
pub const ULTRA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../workflows/ultra");

/// A workflow that shares no name with `ultra`.
pub const TRANSLATION: &str = r#"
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

[tasks]
translate = { prompt = "translate.md", agent = "writer", keep = true }
proofread = { prompt = "proofread.md", agent = "writer" }
"#;

/// The file of the workflow `ultra`.
pub fn ultra() -> &'static str {
    include_str!("../../../../workflows/ultra/workflow.toml")
}

pub fn parse(text: &str) -> Workflow {
    Workflow::parse(text).unwrap_or_else(|problems| panic!("{problems}"))
}
