//! The dock of the open run, and the one tab of the UI that is drawn in a row.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/workspace.tsx` and `look/tabs.tsx`.

use nsh_base::button;
use nsh_base::dock::DockAreaElement;
use nsh_core::EdgeInsets;
use nsh_core::prelude::*;

use super::finish::{raised, ring, veil};
use super::handle::{THUMB, hairline, thumb};
use super::icon::{CLOSE, drawn};
use super::sizes::{CORNER, EDGE, sizes};
use super::{MARGIN, name};
use crate::theme::colour;

/// The space between two tabs.
const APART: f32 = 2.0;

/// The space at the end of a tab, after its cross.
const END: f32 = 3.0;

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

/// What a tab of a [`dock`] shows: `label`, with a line in `text` under it once it is the `selected` one, and, when it
/// `closes`, a cross after it. With a pointer the cross of the tab selected shows, and the one of the tab that the
/// pointer is on. On a touch screen the first alone is there.
pub(crate) fn tab(
    label: &'static str,
    selected: bool,
    closes: Option<impl Fn() + 'static>,
) -> View {
    let size = sizes().tab;
    let cross = closes
        .filter(|_| selected || is_desktop())
        .map(|close| cross(label, selected, close));
    let end = if cross.is_some() { END } else { size.pad };

    view()
        .flex_row()
        .items_center()
        .gap(px(END))
        .min_h(px(size.height))
        .pl(px(size.pad))
        .pr(px(end))
        .child(
            text(label)
                .number_of_lines(1)
                .text_size(px(size.text))
                .font_weight(FontWeight::MEDIUM),
        )
        .children(cross)
        .children(selected.then(|| {
            view()
                .absolute()
                .left(px(size.pad))
                .right(px(size.pad))
                .bottom(px(-4.0 - EDGE))
                .h(px(2.0))
                .rounded(px(1.0))
                .bg(colour(|theme| theme.text))
        }))
}

/// The cross that closes the panel `label`, by `close`. A press reaches 44 points of it on a touch screen, which take
/// more of its own tab than of the next one.
fn cross(label: &str, selected: bool, close: impl Fn() + 'static) -> impl IntoElement {
    let sizes = sizes();
    let side = sizes.icon + 4.0;
    let lacks = if is_desktop() { 0.0 } else { 44.0 - side };
    let shown = if selected {
        "opacity-100"
    } else {
        "opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
    };

    button()
        .accessibility_label(format!("Close {label}"))
        .w(px(side))
        .h(px(side))
        .items_center()
        .justify_center()
        .rounded(px(5.0))
        .text_color(colour(|theme| theme.quiet))
        .hit_slop(EdgeInsets {
            top: px(lacks / 2.0),
            bottom: px(lacks / 2.0),
            left: px((lacks - END).max(0.0)),
            right: px(lacks.min(END)),
        })
        .app_class(Some(SharedString::from(shown)))
        .transition()
        .hover(|style| style.bg(veil(0.1)).text_color(colour(|theme| theme.text)))
        .active(|style| style.bg(veil(0.16)))
        .focus_visible(|style| ring(style, 0.0))
        .on_press(move |_: &()| close())
        .child(drawn(CLOSE, sizes.icon - 2.0))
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
