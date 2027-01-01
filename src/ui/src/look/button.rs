//! The buttons: the main action of a part, the others, the way to another column, and the one that shows a region.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/button.ts` and `look/disclosure.tsx`.

use flow_api::{Colour, Theme};
use nsh_base::{ButtonElement, button};
use nsh_core::prelude::*;

use super::finish::{DIMMED, Finish, PRESSED, clear, lit, ring, ringed, veil};
use super::icon::drawn;
use super::sizes::{CORNER, Control, EDGE, sizes};
use crate::theme::colour;

/// A button of `size`, its ends round, with no ground and no edge: what it shows is in its middle. Its height is its
/// own, whatever the row it is in, so that its ends stay round.
fn pill(size: Control) -> ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(sizes().gap))
        .h(px(size.height))
        .flex_shrink(0.0)
        .px(px(size.pad))
        .rounded(px(size.height / 2.0))
        .border(px(EDGE))
        .border_color(veil(0.0))
        .text_size(px(size.text))
        .hit_slop(size.slop())
        .transition()
        .focus_visible(|style| ring(style, 0.0))
}

/// `button` made of the glass of `finish`. While it takes no press it is dimmed, on the glass of any button.
fn glazed(button: ButtonElement, finish: Finish) -> ButtonElement {
    let off = clear().rest;

    finish
        .rest
        .on(button)
        .hover(move |style| finish.hover.on(style))
        .active(move |style| finish.pressed.on(style))
        .disabled_style(move |style| off.on(style).opacity(DIMMED))
}

/// A button on no ground of its own: a veil under the pointer, a deeper one while it is pressed.
fn bare(size: Control) -> ButtonElement {
    pill(size)
        .hover(|style| style.bg(veil(0.05)))
        .active(|style| style.bg(veil(0.085)))
        .disabled_style(|style| style.opacity(DIMMED))
}

/// The button that goes to another column of a compact window: `label`, in `working`, on no ground of its own, at the
/// start of its line, which its label is aligned with.
pub(crate) fn way(label: &'static str) -> ButtonElement {
    let size = sizes().button;

    bare(size)
        .self_start()
        .ml(px(-size.pad - EDGE))
        .text_color(colour(|theme| theme.working))
        .child(text(label))
}

/// The button of the main action of a part: `label`, in `ground`, on a glass of the colour that `fill` gives, after the
/// line of its `icon`, if any, as an entry of the menu draws it. While it takes no press, it is a button as the others,
/// dimmed, its label in `quiet`.
pub(crate) fn action(
    fill: fn(&Theme) -> Colour,
    icon: Option<&str>,
    label: impl IntoReactive<SharedString>,
) -> ButtonElement {
    let off = colour(|theme| theme.quiet);

    glazed(pill(sizes().button), lit(fill))
        .text_color(colour(|theme| theme.ground))
        .focus_visible(|style| ringed(style, 0.0, |theme| theme.text))
        .disabled_style(move |style| style.text_color(off))
        .children(icon.map(|icon| drawn(icon, sizes().icon)))
        .child(text(label))
}

/// The button of another action: `label`, in `text`, on a clear glass. It is dimmed while it takes no press.
pub(crate) fn quiet(label: impl IntoReactive<SharedString>) -> ButtonElement {
    glazed(pill(sizes().button), clear())
        .text_color(colour(|theme| theme.text))
        .child(text(label))
}

/// Where a region folds, which gives the look of the button that shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fold {
    /// A pane of its own, such as the changes of a file: the button is a row, as wide as the pane.
    Pane,
    /// A text among others, in a column: the button is a small one in `quiet`, whose label is aligned with the texts.
    Line,
}

/// The button that shows a folded region, and folds it again: `label`, in the look of `fold`.
pub(crate) fn fold(label: impl IntoReactive<SharedString>, fold: Fold) -> ButtonElement {
    let sizes = sizes();

    match fold {
        Fold::Pane => button()
            .justify_center()
            .min_h(px(sizes.option.height))
            .px(px(sizes.option.pad))
            .rounded(px(CORNER))
            .border_1()
            .border_color(veil(0.0))
            .text_size(px(sizes.option.text))
            .transition()
            .hover(|style| style.bg(veil(0.05)))
            .active(|style| style.opacity(PRESSED))
            .focus_visible(|style| ring(style, -1.0))
            .child(text(label).font_weight(FontWeight::MEDIUM)),
        // What it says of a region may take several lines in a narrow column.
        Fold::Line => bare(sizes.small)
            .h(auto())
            .min_h(px(sizes.small.height))
            .flex_shrink(1.0)
            .self_start()
            .ml(px(-sizes.small.pad - EDGE))
            .text_color(colour(|theme| theme.quiet))
            .child(text(label)),
    }
}
