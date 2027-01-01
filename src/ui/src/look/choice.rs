//! The options: one of a set, and one of a list that filters.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/choice.tsx`, and the row of the side bar of `examples/gallery/App.tsx`.

use flow_api::{Colour, Theme};
use nsh_base::{RadioElement, radio};
use nsh_core::prelude::*;

use super::finish::{DIMMED, PRESSED, pointed, ring, veil};
use super::sizes::{CORNER, sizes};
use crate::theme::colour;

/// An option of a list that filters, nsh-base's `radio`, named `label`, which says it in `quiet`, then `count` at its
/// end: once it is the `checked` one, in `text`, on `selected`. It is as high as an entry of the menu, or
/// higher for a long name, which wraps.
pub(crate) fn filter(
    label: impl Fn() -> String + Clone + 'static,
    count: impl Fn() -> String + 'static,
    checked: impl Fn() -> bool + Clone + 'static,
) -> RadioElement {
    let sizes = sizes();
    let (quiet, text_ink) = (colour(|theme| theme.quiet), colour(|theme| theme.text));
    let ground = colour(|theme| theme.selected);
    let hover = pointed(checked.clone(), ground, veil(0.05));
    let name = label.clone();

    radio()
        .checked(checked)
        .accessibility_label(move || Some(SharedString::from(name())))
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .min_h(px(sizes.entry.height))
        .px(px(sizes.entry.pad))
        .py(px(4.0))
        .rounded(px(CORNER))
        .border_1()
        .border_color(veil(0.0))
        .text_size(px(sizes.entry.text))
        .text_color(quiet)
        .transition()
        .hover(move |style| style.bg(hover))
        .active(|style| style.opacity(PRESSED))
        .focus_visible(|style| ring(style, 0.0))
        .checked_style(move |style| style.bg(ground).text_color(text_ink))
        .child(text(label).flex_1().min_w(px(0.0)))
        .child(
            text(count)
                .flex_shrink(0.0)
                .text_size(px(sizes.note))
                .tabular_nums()
                .text_color(quiet),
        )
}

/// An option of a set, nsh-base's `radio`, which says `label` after a ring: in an edge, and once it is the `checked`
/// one, on a veil, its edge and its ring in the colour that `tone` gives. It is dimmed while it takes no press.
pub(crate) fn option(
    label: String,
    tone: fn(&Theme) -> Colour,
    checked: impl Fn() -> bool + Clone + 'static,
) -> RadioElement {
    let sizes = sizes();
    let tone = colour(tone);
    let hover = pointed(checked.clone(), tone, veil(0.3));

    radio()
        .checked(checked.clone())
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .min_h(px(sizes.option.height))
        .px(px(sizes.option.pad))
        .py(px(6.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(veil(0.15))
        .text_size(px(sizes.option.text))
        .text_color(colour(|theme| theme.text))
        .transition()
        .hover(move |style| style.border_color(hover))
        .active(|style| style.opacity(PRESSED))
        .checked_style(move |style| style.bg(veil(0.08)).border_color(tone))
        .focus_visible(|style| ring(style, 0.0))
        .disabled_style(|style| style.opacity(DIMMED))
        .child(mark(tone, checked))
        .child(text(label).flex_1().min_w(px(0.0)))
}

/// The ring of an option, and once it is `checked`, a disc of `tone` with a dot in it. Screen readers hear the option.
fn mark(tone: AdaptiveColor, checked: impl Fn() -> bool + Clone + 'static) -> View {
    let sizes = sizes();
    let dot = colour(|theme| theme.ground);

    view()
        .accessibility_elements_hidden(true)
        .w(px(sizes.ring))
        .h(px(sizes.ring))
        .flex_shrink(0.0)
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(colour(|theme| theme.edge))
        .transition_colors()
        .project_checked(checked.clone())
        .checked(move |style| style.bg(tone).border_color(tone))
        .child(when(checked, move || {
            view()
                .w(px(sizes.dot))
                .h(px(sizes.dot))
                .rounded_full()
                .bg(dot)
        }))
}
