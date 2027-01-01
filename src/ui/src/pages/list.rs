//! The list of the runs.

use nsh_base::ColumnVisibility;
use nsh_core::prelude::*;

use crate::components::card;
use crate::runs::grouped;
use crate::store::{self, Feed};
use crate::theme::colour;

/// The runs of the repository `repo` that `search` finds, in their groups, each a card that a press opens, and shows
/// alone in `column` on a compact window. The shell places it.
pub(crate) fn list(
    search: Signal<String>,
    repo: Signal<Option<String>>,
    column: Signal<ColumnVisibility>,
) -> View {
    let quiet = colour(|theme| theme.quiet);
    let groups = move || repo.with(|repo| grouped(&store::runs(), &search.get(), repo.as_deref()));

    view()
        .gap(px(24.0))
        .child(when(
            move || store::feed() == Feed::Live && store::runs().is_empty(),
            move || text("No run yet.").mx(px(8.0)).text_color(quiet),
        ))
        .child(each(
            groups,
            |(group, _)| *group,
            move |shown, _| {
                let group = shown.with_untracked(|(group, _)| *group);
                let cards = move || shown.with(|(_, runs)| runs.clone());

                view()
                    .gap(px(8.0))
                    .child(
                        text(group.heading())
                            .mx(px(8.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(quiet),
                    )
                    .child(each(
                        cards,
                        |run| run.name.clone(),
                        move |run, _| card(run, column),
                    ))
            },
        ))
}
