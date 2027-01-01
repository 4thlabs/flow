//! The list of the runs.

mod row;

use nsh_base::ColumnVisibility;
use nsh_core::prelude::*;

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
    let quiet = colour(|theme| theme.quiet);
    let attention = colour(|theme| theme.attention);
    let groups = move || repo.with(|repo| grouped(&store::runs(), &search.get(), repo.as_deref()));

    view()
        .gap(px(18.0))
        .child(when(
            move || store::feed() == Feed::Live && store::runs().is_empty(),
            move || text("No run yet.").mx(px(12.0)).text_color(quiet),
        ))
        .child(each(
            groups,
            |(group, _)| *group,
            move |shown, _| {
                let group = shown.with_untracked(|(group, _)| *group);
                let rows = move || shown.with(|(_, runs)| runs.clone());

                view()
                    .gap(px(2.0))
                    .child(
                        text(group.heading())
                            .mx(px(12.0))
                            .mb(px(6.0))
                            .text_size(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if group == Group::Waits {
                                attention
                            } else {
                                quiet
                            }),
                    )
                    .child(each(
                        rows,
                        |run| run.name.clone(),
                        move |run, _| row(run, column),
                    ))
            },
        ))
}
