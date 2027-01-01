//! The tabs of the open run.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/tabs.tsx`.

use nsh_base::{TabElement, TabsElement, tab, tabs};
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;

use super::MARGIN;
use super::finish::{PRESSED, pointed, ring, veil};
use super::sizes::{CORNER, EDGE, sizes};
use crate::theme::colour;

/// A row of tabs, nsh-base's `tabs`, named `label`, each one a [`part`]: over a line in `line`, with a line in `text`
/// under the open one. The label of the first is aligned with what the page shows.
pub(crate) fn parts(label: &'static str) -> TabsElement {
    let text_ink = colour(|theme| theme.text);

    tabs()
        .orientation(Axis::Horizontal)
        .accessibility_label(label)
        .flex_row()
        .flex_wrap()
        .gap_x(px(2.0))
        .pt(px(3.0))
        .px(px(MARGIN - sizes().tab.pad - EDGE))
        .border_b_1()
        .border_b_color(colour(|theme| theme.line))
        .indicator_style(move |style| {
            style
                .bottom(px(0.0))
                .h(px(2.0))
                .rounded(px(1.0))
                .bg(text_ink)
        })
}

/// A tab of [`parts`], nsh-base's `tab`, named `label`: in `quiet`, in `text` on a veil under the pointer, and once it
/// is the `selected` one, in `text`.
pub(crate) fn part(
    label: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
) -> TabElement {
    let size = sizes().tab;
    let text_ink = colour(|theme| theme.text);
    let hover = pointed(selected, veil(0.0), veil(0.05));

    tab()
        .selected(selected)
        .accessibility_label(label)
        .min_h(px(size.height))
        .justify_center()
        .px(px(size.pad))
        .mb(px(4.0))
        .rounded(px(CORNER))
        .border(px(EDGE))
        .border_color(veil(0.0))
        .text_size(px(size.text))
        .hit_slop(size.slop())
        .transition()
        .text_color(colour(|theme| theme.quiet))
        .hover(move |style| style.bg(hover).text_color(text_ink))
        .selected_style(move |style| style.text_color(text_ink))
        .active(|style| style.opacity(PRESSED))
        .focus_visible(|style| ring(style, 0.0))
        .child(text(label).font_weight(FontWeight::MEDIUM))
}
