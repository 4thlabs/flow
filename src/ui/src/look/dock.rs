//! The dock of the open run, and the one tab of the UI that is drawn in a row.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/workspace.tsx` and `look/tabs.tsx`.

use nsh_base::dock::DockAreaElement;
use nsh_core::prelude::*;

use super::button::ink_inset;
use super::finish::{raised, veil};
use super::handle::{THUMB, hairline, thumb};
use super::sizes::{CORNER, EDGE, sizes};
use super::{MARGIN, name};
use crate::theme::colour;

/// The space between two tabs.
const APART: f32 = 2.0;

/// The space under a tab, over the line of its row.
const BELOW: f32 = 4.0;

/// The space between the tabs and what ends their row.
const END: f32 = 6.0;

/// The shape and the states of a tab, in nsh's tokens: no style reaches those of a part of nsh's dock.
const TAB: &str = "group mb-1 rounded-lg border border-transparent text-muted-foreground transition \
    hover:bg-foreground/5 hover:text-foreground selected:text-foreground selected:bg-transparent \
    selected:hover:bg-transparent active:opacity-70 \
    focus-visible:border-ring focus-visible:outline-[3px] focus-visible:outline-ring/15";

/// `area`, nsh-base's `dock_area`, whose groups have a row of tabs, each drawn by [`tab`], over a line in `line`: the
/// lines and the thumbs of its handles are those of the columns, and the place that a tab pulled would take is in
/// `working`. The label of the first tab is aligned with what a page shows.
pub(crate) fn dock(area: DockAreaElement) -> DockAreaElement {
    let (line, working) = (colour(|theme| theme.line), colour(|theme| theme.working));
    let size = sizes().tab;

    area.group_style(|style| style.flex_1())
        .tab_bar_style(move |style| {
            style
                .flex_row()
                .pt(px(3.0))
                .border_b_1()
                .border_b_color(line)
        })
        // The space before the first tab scrolls with it: a row with more tabs than it holds goes to both its edges.
        .tab_class(format!(
            "{TAB} mr-[{APART}px] first:ml-[{}px]",
            MARGIN - size.pad - EDGE
        ))
        .content_style(|style| style.flex_1())
        .handle_style(hairline)
        .handle_thumb_class(THUMB)
        .handle_thumb_style(thumb)
        .drop_indicator_style(move |style| {
            style
                .rounded(px(CORNER))
                .border_2()
                .border_color(working)
                .bg(working.opacity(0.14))
        })
}

/// What a tab of a [`dock`] shows: `label`, with a line in `text` under it once it is the `selected` one.
pub(crate) fn tab(label: &'static str, selected: bool) -> View {
    let size = sizes().tab;

    view()
        .justify_center()
        .min_h(px(size.height))
        .px(px(size.pad))
        .child(
            text(label)
                .number_of_lines(1)
                .text_size(px(size.text))
                .font_weight(FontWeight::MEDIUM),
        )
        .children(selected.then(|| {
            view()
                .absolute()
                .left(px(size.pad))
                .right(px(size.pad))
                .bottom(px(-BELOW - EDGE))
                .h(px(2.0))
                .rounded(px(1.0))
                .bg(colour(|theme| theme.text))
        }))
}

/// The end of the row of tabs of a [`dock`], which stays there as the tabs scroll: what acts on the panel that shows,
/// `acts`, its ink on the same vertical as the end of what a page shows.
pub(crate) fn bar_end(acts: Option<impl IntoElement>) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_end()
        .h(px(sizes().tab.height + 2.0 * EDGE))
        .pl(px(END))
        .pr(px(MARGIN - ink_inset()))
        .children(acts)
}

/// What follows the pointer while the user pulls the tab `label`: its name, on a small surface over the page.
pub(crate) fn dragged(label: &'static str) -> View {
    view()
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(CORNER))
        .bg(colour(|theme| theme.panel))
        .border_1()
        .border_color(veil(0.15))
        .shadow(raised())
        .child(name(label))
}
