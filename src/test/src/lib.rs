//! The tests of a workflow, which need no agent: the cases of its `cases.toml`, each with the transition that it takes,
//! the value that an expression gives, or the problems that the checks find in a report; then random runs, with
//! made-up reports, each checked as a real one, that must end or come to the task of `stuck`.
//!
//! `flow test` calls it on the workflow of a folder, and the tests `cases` and `simulation` of flow-core on each workflow
//! of `workflows/`.

mod cases;
mod draw;
mod failure;
mod made_up;
mod simulation;

pub use cases::Cases;
pub use draw::Draw;
pub use failure::{Failure, Wrong};
pub use made_up::{answer, push, question, report, run, step, words};
pub use simulation::{Seeds, Summary, simulate};
