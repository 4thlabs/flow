//! Where the stream of the runs is.

use nsh_core::prelude::*;

use crate::store::{self, Feed};
use crate::theme::colour;

/// `Connection`, then a dot and `Live`, `Connecting…` or `Not live`, and below, why it is not, in full.
pub(super) fn stream() -> impl IntoElement {
    let (quiet, working) = (colour(|theme| theme.quiet), colour(|theme| theme.working));
    let attention = colour(|theme| theme.attention);

    dynamic(move || {
        let feed = store::feed();
        let (said, dot) = match &feed {
            Feed::Live => ("Live", working),
            Feed::Connecting => ("Connecting…", quiet),
            Feed::Lost(_) => ("Not live", attention),
        };
        let why = match feed {
            Feed::Lost(why) => Some(text(why).text_color(attention)),
            Feed::Live | Feed::Connecting => None,
        };

        view()
            .gap(px(4.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(text("Connection"))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(7.0))
                            .child(view().w(px(8.0)).h(px(8.0)).rounded_full().bg(dot))
                            .child(text(said)),
                    ),
            )
            .children(why)
    })
}
