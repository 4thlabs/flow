//! The rows: one of a list, the one of a file, and an entry of the menu.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/surface.tsx`, and the row of the side bar of `examples/gallery/App.tsx`.

use nsh_base::{ButtonElement, TabElement, button, tab};
use nsh_core::prelude::*;

use super::finish::{PRESSED, pointed, ring, veil};
use super::icon::drawn;
use super::sizes::{CORNER, EDGE, sizes};
use super::space::ROW;
use super::text::note;
use crate::theme::colour;

/// A row of a list, nsh-base's `button`, which a press opens: on no ground of its own, on a veil under the pointer, and
/// on `selected` once it is the `selected` one. What it shows is the caller's.
pub(crate) fn row(selected: impl Fn() -> bool + Clone + 'static) -> ButtonElement {
    let ground = colour(|theme| theme.selected);
    let hover = pointed(selected.clone(), ground, veil(0.05));

    button()
        .selected(selected)
        .min_h(px(sizes().option.height))
        .px(px(ROW - EDGE))
        .py(px(10.0))
        .rounded(px(CORNER))
        .border_1()
        .border_color(veil(0.0))
        .transition()
        .hover(move |style| style.bg(hover))
        .selected_style(move |style| style.bg(ground))
        .active(|style| style.opacity(PRESSED))
        .focus_visible(|style| ring(style, 0.0))
}

/// The row of a file in a list, a [`row`] named by its `path`, which it says, then its `counts` in `quiet` at its end,
/// and under them a [`note`], `note_of`, when it has one.
pub(crate) fn file(
    path: String,
    counts: impl Fn() -> String + 'static,
    note_of: impl Fn() -> Option<&'static str> + 'static,
    selected: impl Fn() -> bool + Clone + 'static,
) -> ButtonElement {
    let quiet = colour(|theme| theme.quiet);

    row(selected)
        .accessibility_label(path.clone())
        .justify_center()
        .gap(px(2.0))
        .text_size(px(sizes().body))
        .child(
            view()
                .flex_row()
                .justify_between()
                .gap(px(10.0))
                .child(text(path).flex_1().min_w(px(0.0)))
                .child(
                    text(counts)
                        .whitespace_nowrap()
                        .flex_shrink(0.0)
                        .tabular_nums()
                        .text_color(quiet),
                ),
        )
        .child(dynamic(move || note_of().map(note)))
}

/// An entry of a menu, nsh-base's `tab`, which says `label` after its icon, a line along `icon`, an SVG path in a box
/// of 18 points: in `quiet`, on a veil under the pointer, and once it is the `selected` one, in `text`, on `selected`.
/// What follows the label, such as a badge, is the caller's child.
pub(crate) fn entry(
    label: &'static str,
    icon: &str,
    selected: impl Fn() -> bool + Copy + 'static,
) -> TabElement {
    let sizes = sizes();
    let (quiet, text_ink) = (colour(|theme| theme.quiet), colour(|theme| theme.text));
    let ground = colour(|theme| theme.selected);
    let hover = pointed(selected, ground, veil(0.05));
    let ink = move || if selected() { text_ink } else { quiet };

    tab()
        .selected(selected)
        .accessibility_label(label)
        .flex_row()
        .items_center()
        .gap(px(9.0))
        .min_h(px(sizes.entry.height))
        .px(px(sizes.entry.pad))
        .rounded(px(CORNER))
        .border_1()
        .border_color(veil(0.0))
        .text_size(px(sizes.entry.text))
        .transition()
        .hover(move |style| style.bg(hover))
        .selected_style(move |style| style.bg(ground))
        .active(|style| style.opacity(PRESSED))
        .focus_visible(|style| ring(style, 0.0))
        .child(drawn(icon, sizes.icon).test_id("icon").text_color(ink))
        .child(
            text(label)
                .flex_1()
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink),
        )
}
