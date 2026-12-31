//! The list of the runs.

use nsh_core::prelude::*;

use crate::components::card;
use crate::runs::grouped;
use crate::store::{self, Feed};
use crate::theme::colour;

/// The runs that `search` finds, in their groups, each a card that a press opens.
pub(crate) fn list(search: Signal<String>) -> impl IntoElement {
    let quiet = colour(|theme| theme.quiet);
    let groups = move || grouped(&store::runs(), &search.get());

    view()
        .test_id("runs")
        .label("Runs")
        .basis(px(290.0))
        .flex_grow(1.0)
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .px(px(16.0))
        .pt(px(20.0))
        .pb(px(28.0))
        .gap(px(24.0))
        .border_r_1()
        .border_r_color(colour(|theme| theme.line))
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
                    .child(each(cards, |run| run.name.clone(), move |run, _| card(run)))
            },
        ))
}
