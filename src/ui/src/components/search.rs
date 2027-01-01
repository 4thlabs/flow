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
        .min_h(px(44.0))
        .px(px(14.0))
        .rounded(px(10.0))
        .bg(colour(|theme| theme.panel))
        .border_1()
        .border_color(colour(|theme| theme.edge))
        .text_color(colour(|theme| theme.text))
}
