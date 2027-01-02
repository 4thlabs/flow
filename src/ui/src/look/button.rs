//! The buttons: the main action of a part, the others, the way to another column, and the one that shows a region.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/button.ts` and `look/disclosure.tsx`.

use flow_api::{Colour, Theme};
use nsh_base::{ButtonElement, ToolbarElement, button};
use nsh_core::prelude::*;

use super::finish::{DIMMED, Finish, PRESSED, clear, lit, ring, ringed, veil};
use super::icon::{CLOSE, DOWN, LESS, MORE, PANELS, WHOLE, drawn};
use super::sizes::{CORNER, Control, EDGE, sizes};
use crate::theme::colour;

/// What is at the left of buttons, on their line: `said` is in its middle, and goes lower when it takes more lines.
pub(crate) fn beside(said: impl IntoElement) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(sizes().button.height))
        .justify_center()
        .child(said)
}

/// How far the buttons of a drawing are from the edges of its place.
const NEAR: f32 = 10.0;

/// How much of its icon a cross takes, its line included.
const CROSS: f32 = 0.5;

/// A button of `size`, its ends round, with no ground and no edge: what it shows is in its middle. It is higher when
/// the system makes its label larger.
fn pill(size: Control) -> ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(sizes().gap))
        .min_h(px(size.height))
        .flex_shrink(0.0)
        .px(px(size.pad))
        .rounded_full()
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

/// The button that goes to another column: `label`, in `working`, on no ground of its own, at the start of its line,
/// where its label starts `inset` points in, as the texts that it is above.
pub(crate) fn way(label: &'static str, inset: f32) -> ButtonElement {
    let size = sizes().button;

    bare(size)
        .self_start()
        .ml(px(inset - size.pad - EDGE))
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

/// The button of another action that an icon says, the one of the panels, named `name` for the screen readers: as wide
/// as it is high, on the glass of [`quiet`].
pub(crate) fn panels(name: &'static str) -> ButtonElement {
    let size = Control {
        pad: 0.0,
        ..sizes().button
    };

    glazed(pill(size), clear())
        .w(px(size.height))
        .accessibility_label(name)
        .text_color(colour(|theme| theme.text))
        .child(drawn(PANELS, sizes().icon))
}

/// The button on no ground that closes what it is beside, a cross named `name` for the screen readers.
pub(crate) fn close(name: impl Into<SharedString>) -> ButtonElement {
    small_icon(CLOSE, name)
}

/// What a button of [`tools`] does to a drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    /// Makes it smaller.
    Out,
    /// Makes it larger.
    In,
    /// Shows it whole.
    Fit,
}

/// The button of [`tools`] that does `tool`, an icon named `name` for the screen readers.
pub(crate) fn tool(tool: Tool, name: &'static str) -> ButtonElement {
    let icon = match tool {
        Tool::Out => LESS,
        Tool::In => MORE,
        Tool::Fit => WHOLE,
    };

    small_icon(icon, name)
}

/// The buttons of a drawing, each a [`tool`], on a capsule over it, in the corner of its place at the bottom right.
pub(crate) fn tools(bar: ToolbarElement) -> ToolbarElement {
    bar.absolute()
        .right(px(NEAR))
        .bottom(px(NEAR))
        .flex_row()
        .p(px(2.0))
        .rounded_full()
        .bg(colour(|theme| theme.panel))
        .border(px(EDGE))
        .border_color(colour(|theme| theme.line))
}

/// A small button on no ground, as wide as it is high: the icon along `path`, in `quiet`, named `name` for the screen
/// readers.
fn small_icon(path: &str, name: impl Into<SharedString>) -> ButtonElement {
    let size = Control {
        pad: 0.0,
        ..sizes().small
    };

    bare(size)
        .w(px(size.height))
        .accessibility_label(name.into())
        .text_color(colour(|theme| theme.quiet))
        .child(drawn(path, sizes().icon))
}

/// How far from the edge of the button of [`close`] its cross is drawn.
pub(super) fn ink_inset() -> f32 {
    (sizes().small.height - CROSS * sizes().icon) / 2.0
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
            .flex_shrink(1.0)
            .self_start()
            .ml(px(-sizes.small.pad - EDGE))
            .text_color(colour(|theme| theme.quiet))
            .child(text(label)),
    }
}

/// The line at the top of a panel that folds: what it says is the caller's, and a mark at its end points up while the
/// panel `is_open`, down else.
pub(crate) fn folds(
    is_open: impl Fn() -> bool + Copy + 'static,
    said: impl IntoElement,
) -> ButtonElement {
    let sizes = sizes();
    let text_ink = colour(|theme| theme.text);
    let quiet = colour(|theme| theme.quiet);
    let around = Control {
        height: sizes.icon,
        ..sizes.button
    };

    button()
        .expanded(move || Some(is_open()))
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .rounded(px(CORNER))
        .hit_slop(around.slop())
        .text_color(quiet)
        .transition()
        .hover(move |style| style.text_color(text_ink))
        .active(|style| style.opacity(PRESSED))
        .focus_visible(|style| ring(style, 4.0))
        .child(view().flex_1().min_w(px(0.0)).child(said))
        .child(
            drawn(DOWN, sizes.icon)
                .transition_transform()
                .rotate(move || deg(if is_open() { 180.0 } else { 0.0 })),
        )
}
