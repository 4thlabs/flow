//! The workflows that the tests read.

use flow_core::Workflow;

const NOTE: &str = include_str!("../../../../docs/workflow-format.md");

/// A workflow that shares no name with the one of the note.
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
keep = true

[tasks]
translate = { prompt = "translate.md", agent = "writer" }
proofread = { prompt = "proofread.md", agent = "writer" }
"#;

/// The example of the note: the first block of TOML in it.
pub fn example() -> &'static str {
    let (_, rest) = NOTE
        .split_once("```toml\n")
        .expect("the note has an example");
    let (example, _) = rest.split_once("```").expect("the example ends");

    example
}

pub fn parse(text: &str) -> Workflow {
    Workflow::parse(text).unwrap_or_else(|problems| panic!("{problems}"))
}
