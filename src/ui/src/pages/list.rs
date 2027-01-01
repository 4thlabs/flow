//! The list of the runs.

mod row;

use nsh_base::ColumnVisibility;
use nsh_core::prelude::*;

use crate::look;
use crate::runs::{Group, grouped};
use crate::store::{self, Feed};
use crate::theme::colour;

use row::row;

/// The runs of the repository `repo` that `search` finds, in their groups, each a row that a press opens, and shows
/// alone in `column` on a compact window. The shell places it.
pub(crate) fn list(
    search: Signal<String>,
    repo: Signal<Option<String>>,
    column: Signal<ColumnVisibility>,
) -> View {
    let attention = colour(|theme| theme.attention);
    let groups = move || repo.with(|repo| grouped(&store::runs(), &search.get(), repo.as_deref()));

    view()
        .gap(px(look::PARTS))
        .child(when(
            move || store::feed() == Feed::Live && store::runs().is_empty(),
            move || look::aside("No run yet.").mx(px(look::ROW)),
        ))
        .child(each(
            groups,
            |(group, _)| *group,
            move |shown, _| {
                let group = shown.with_untracked(|(group, _)| *group);
                let rows = move || shown.with(|(_, runs)| runs.clone());
                let heading = look::section(group.heading())
                    .mx(px(look::ROW))
                    .mb(px(look::NAMED));

                view()
                    .gap(px(2.0))
                    .child(match group {
                        Group::Waits => heading.text_color(attention),
                        _ => heading,
                    })
                    .child(each(
                        rows,
                        |run| run.name.clone(),
                        move |run, _| row(run, column),
                    ))
            },
        ))
}
