//! The details of the open run: what flow knows of it, a name and a value on each line.

use flow_api::{RunDetail, Status};
use nsh_core::prelude::*;

use crate::{look, store};

/// The width of the names.
const NAMES: f32 = 104.0;

/// What flow knows of a run, each thing after its name.
type Lines = Vec<(&'static str, String)>;

/// What flow knows of the open run: what it has none of has no line.
pub(super) fn details() -> impl IntoElement {
    let lines = move || store::open_detail().as_ref().map(lines).unwrap_or_default();

    view()
        .test_id("details")
        .selectable(true)
        .px(px(look::MARGIN))
        .py(px(look::TOP))
        .gap(px(10.0))
        .child(each(
            lines,
            |(name, _)| *name,
            |line, _| {
                view()
                    .flex_row()
                    .gap(px(12.0))
                    .child(
                        look::aside(line.with_untracked(|(name, _)| *name))
                            .w(px(NAMES))
                            .flex_shrink(0.0),
                    )
                    .child(
                        look::plain(move || line.with(|(_, value)| value.clone()))
                            .flex_1()
                            .min_w(px(0.0)),
                    )
            },
        ))
}

/// What `detail` says of its run, in the order that they show.
fn lines(detail: &RunDetail) -> Lines {
    let run = &detail.run;
    let link = match &run.status {
        Status::Ready { link } => Some(link.clone()),
        _ => None,
    };
    let lines = [
        ("Run", Some(run.name.clone())),
        ("Repository", Some(run.repo.clone())),
        ("Subject", Some(run.subject.clone())),
        ("Workflow", Some(run.workflow.clone())),
        ("State", Some(run.state.clone())),
        ("Pull request", link),
        ("Worktree", detail.worktree.clone()),
        ("Journal", Some(detail.folder.clone())),
    ];

    lines
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
}
