//! The surfaces and the marks: the panel of what waits for the user, a row over a line, a dot and a count.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/surface.tsx` and `look/tabs.tsx`.

use nsh_core::prelude::*;

use super::sizes::sizes;
use crate::theme::colour;

/// The panel of what waits for the user, such as a question or a refusal: on `panel`, in an edge of `attention`.
pub(crate) fn waits() -> View {
    let sizes = sizes();

    view()
        .gap(px(12.0))
        .p(px(sizes.surface))
        .rounded(px(sizes.corner))
        .bg(colour(|theme| theme.panel))
        .border_1()
        .border_color(colour(|theme| theme.attention))
}

/// A row of a page over a line, such as a workflow or a setting: what it holds is the caller's.
pub(crate) fn lined() -> View {
    view()
        .py(px(sizes().surface))
        .border_t_1()
        .border_t_color(colour(|theme| theme.line))
}

/// A dot of 10 points in `ink`, or a ring of it when it is not `filled`: the mark of a status or of the stream. Screen
/// readers do not hear it: the text beside it says what it marks.
pub(crate) fn dot(ink: AdaptiveColor, filled: bool) -> View {
    view()
        .accessibility_elements_hidden(true)
        .w(px(10.0))
        .h(px(10.0))
        .flex_shrink(0.0)
        .rounded_full()
        .border(px(2.0))
        .border_color(ink)
        .style_with(move |style| if filled { style.bg(ink) } else { style })
}

/// How many things wait for the user, `count`, in `attention`, in a capsule of the same.
pub(crate) fn badge(count: impl Fn() -> usize + 'static) -> View {
    let size = sizes().badge;
    let attention = colour(|theme| theme.attention);

    view()
        .min_w(px(size.height + 2.0))
        .h(px(size.height))
        .px(px(size.pad))
        .rounded(px(size.height / 2.0))
        .border_1()
        .border_color(attention)
        .items_center()
        .justify_center()
        .child(
            text(move || count().to_string())
                .text_size(px(size.text))
                .font_weight(FontWeight::SEMIBOLD)
                .tabular_nums()
                .text_color(attention),
        )
}
