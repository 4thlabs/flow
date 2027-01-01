//! Where the stream of the runs is, as the side bar says it, and on a compact window the column open.

use nsh_core::prelude::*;

use crate::look;
use crate::store::{self, Feed};
use crate::theme::colour;

/// `Connection`, then a dot and `Live`, `Connecting…` or `Not live`, and below, why it is not, in full.
pub(crate) fn stream() -> impl IntoElement {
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
            Feed::Lost(why) => Some(look::aside(why).text_color(attention)),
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
                    .child(look::aside("Connection"))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(7.0))
                            .child(look::dot(dot, true))
                            .child(look::aside(said)),
                    ),
            )
            .children(why)
    })
}
