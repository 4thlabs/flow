//! The line of the stream of the runs.

use nsh_core::prelude::*;

use crate::store::{self, Feed};
use crate::theme::colour;

/// What the stream is, while it is not live: nothing once it is.
pub(crate) fn stream() -> impl IntoElement {
    let quiet = colour(|theme| theme.quiet);
    let attention = colour(|theme| theme.attention);

    dynamic(move || {
        let (said, ink) = match store::feed() {
            Feed::Live => return None,
            Feed::Connecting => ("Connecting to flow…".to_owned(), quiet),
            Feed::Lost(why) => (format!("Not live, trying again: {why}"), attention),
        };

        Some(
            text(said)
                .px(px(24.0))
                .py(px(8.0))
                .border_b_1()
                .border_b_color(colour(|theme| theme.line))
                .text_color(ink),
        )
    })
}
