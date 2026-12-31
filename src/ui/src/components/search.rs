//! The search of the runs.

use nsh_base::input;
use nsh_core::prelude::*;

use crate::theme::colour;

/// The field that finds a run, which writes what is typed in `text`.
pub(crate) fn search(text: Signal<String>) -> impl IntoElement {
    input()
        .value(move || text.get())
        .on_change(move |typed: &str| text.set(typed.to_owned()))
        .placeholder("Find a run")
        .placeholder_color(colour(|theme| theme.quiet).dark)
        .label("Find a run")
        .basis(px(260.0))
        .flex_grow(1.0)
        .flex_shrink(1.0)
        .max_w(px(560.0))
        .min_h(px(44.0))
        .px(px(16.0))
        .rounded(px(22.0))
        .bg(colour(|theme| theme.panel))
        .border_1()
        .border_color(colour(|theme| theme.edge))
        .text_color(colour(|theme| theme.text))
}
