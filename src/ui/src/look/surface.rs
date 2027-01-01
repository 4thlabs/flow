//! The surfaces and the marks: the ground of the window, a panel, a row over a line, a dot, a place and a count.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/surface.tsx` and `look/tabs.tsx`.

use nsh_core::prelude::*;

use super::AS_WRITTEN;
use super::finish::raised;
use super::sizes::sizes;
use super::text::name_line;
use crate::theme::colour;

/// What the whole window is in, on `ground`, in `text`. Its texts read as they are written, [`AS_WRITTEN`]: what is over
/// the page, such as a list that opens, takes it from here too.
pub(crate) fn root() -> View {
    view()
        .flex_1()
        .bg(colour(|theme| theme.ground))
        .text_color(colour(|theme| theme.text))
        .font_feature_settings(AS_WRITTEN)
}

/// A panel, on `panel`, in an edge of `line`.
pub(crate) fn panel() -> View {
    let sizes = sizes();

    view()
        .gap(px(12.0))
        .p(px(sizes.surface))
        .rounded(px(sizes.corner))
        .bg(colour(|theme| theme.panel))
        .border_1()
        .border_color(colour(|theme| theme.line))
}

/// The [`panel`] of what waits for the user, such as a question or a refusal: in an edge of `attention`.
pub(crate) fn waits() -> View {
    panel().border_color(colour(|theme| theme.attention))
}

/// `panel` over the page, which its shadow parts it from.
pub(crate) fn floating(panel: View) -> View {
    panel.shadow(raised())
}

/// A row of a page over a line, such as a workflow or a setting: what it holds is the caller's.
pub(crate) fn lined() -> View {
    view()
        .py(px(sizes().surface))
        .border_t_1()
        .border_t_color(colour(|theme| theme.line))
}

/// A row of a page with a line below it, such as a point: what it holds is the caller's.
pub(crate) fn lined_below() -> View {
    view()
        .py(px(sizes().surface))
        .border_b_1()
        .border_b_color(colour(|theme| theme.line))
}

/// A column with a line at its right, which parts it from the next one.
pub(crate) fn lined_right() -> View {
    view()
        .border_r_1()
        .border_r_color(colour(|theme| theme.line))
}

/// The line that ties an entry of a story to the one below it.
pub(crate) fn thread() -> View {
    view().w(px(3.0)).bg(colour(|theme| theme.line))
}

/// The side of a [`dot`].
const DOT: f32 = 10.0;

/// A dot of 10 points in `ink`, or a ring of it when it is not `filled`: the mark of a status or of the stream. Screen
/// readers do not hear it: the text beside it says what it marks.
pub(crate) fn dot(ink: AdaptiveColor, filled: bool) -> View {
    view()
        .accessibility_elements_hidden(true)
        .w(px(DOT))
        .h(px(DOT))
        .flex_shrink(0.0)
        .rounded_full()
        .border(px(2.0))
        .border_color(ink)
        .style_with(move |style| if filled { style.bg(ink) } else { style })
}

/// A [`dot`] at the left of a name, in the middle of its first line.
pub(crate) fn dot_by_name(ink: AdaptiveColor, filled: bool) -> View {
    dot(ink, filled).mt(px((name_line() - DOT) / 2.0))
}

/// The box of a place of flow: in `working` when it is `taken`, else its edge alone.
pub(crate) fn place(taken: bool) -> View {
    let (working, edge) = (colour(|theme| theme.working), colour(|theme| theme.edge));

    view()
        .w(px(16.0))
        .h(px(10.0))
        .rounded(px(3.0))
        .border(px(1.5))
        .border_color(if taken { working } else { edge })
        .style_with(move |style| if taken { style.bg(working) } else { style })
}

/// How many things wait for the user, `count`, in `attention`, in a capsule of the same.
pub(crate) fn badge(count: impl Fn() -> usize + 'static) -> View {
    let size = sizes().badge;
    let attention = colour(|theme| theme.attention);

    view()
        .test_id("badge")
        .min_w(px(size.height + 2.0))
        .min_h(px(size.height))
        .px(px(size.pad))
        .rounded_full()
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
