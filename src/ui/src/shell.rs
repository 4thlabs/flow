//! The shell of the UI, with no logic of a page: nsh's split view, whose three columns are the side bar, the runs and
//! the open run. On a compact window it shows one column at a time, and a button goes from one to the next.

use nsh_base::{ColumnVisibility, nav_page, nav_stack, split_view};
use nsh_core::LineHeight;
use nsh_core::element::NavStack;
use nsh_core::platform::SizeClass;
use nsh_core::prelude::*;

use crate::components::{places, search, stream};
use crate::look;
use crate::pages::{list, run};
use crate::theme::colour;

/// The width of the side bar, and the one of the runs, those of the mock-up. The open run takes the rest.
const SIDEBAR: f32 = 224.0;
const CONTENT: f32 = 300.0;

/// The shell, on what the store holds. Nothing in it changes flow: opening a run only reads, so all of it works while
/// the stream is lost.
pub(crate) fn shell() -> impl IntoElement {
    // What is typed in the search, which the list alone reads: the view's own, not flow's.
    let typed = signal(String::new());
    // The column the user is at on a compact window, where one shows: the runs first. A wide window shows them all.
    let column = signal(ColumnVisibility::DoubleColumn);
    let compact = move || horizontal_size_class() == SizeClass::Compact;

    split_view()
        .flex_1()
        .sidebar_width(px(SIDEBAR))
        .content_width(px(CONTENT))
        .column_visibility(move || {
            Some(if compact() {
                column.get()
            } else {
                ColumnVisibility::All
            })
        })
        .on_column_visibility_change(move |shown: &ColumnVisibility| column.set(*shown))
        .sidebar(page(
            "side",
            colour(|theme| theme.well),
            view()
                .flex_grow(1.0)
                .border_r_1()
                .border_r_color(colour(|theme| theme.line))
                .gap(px(20.0))
                .px(px(12.0))
                .pt(px(20.0))
                .pb(px(16.0))
                .child(
                    text("flow")
                        .px(px(12.0))
                        .text_size(px(26.0))
                        .line_height(LineHeight::Multiple(1.0))
                        .font_weight(FontWeight::EXTRA_BOLD),
                )
                .child(
                    view()
                        .mt(auto())
                        .gap(px(8.0))
                        .child(places())
                        .child(stream()),
                ),
        ))
        .content(page(
            "runs",
            colour(|theme| theme.ground),
            view()
                .flex_grow(1.0)
                .border_r_1()
                .border_r_color(colour(|theme| theme.line))
                .gap(px(18.0))
                .px(px(12.0))
                .pt(px(18.0))
                .pb(px(28.0))
                .child(when(compact, move || {
                    look::way("Menu").on_press(move |_: &()| column.set(ColumnVisibility::All))
                }))
                .child(search(typed))
                .child(list(typed, column)),
        ))
        .detail(page(
            "open",
            colour(|theme| theme.ground),
            view()
                .flex_grow(1.0)
                .px(px(28.0))
                .pt(px(20.0))
                .pb(px(28.0))
                .gap(px(12.0))
                .child(when(compact, move || {
                    look::way("Runs")
                        .on_press(move |_: &()| column.set(ColumnVisibility::DoubleColumn))
                }))
                .child(run()),
        ))
}

/// A column of the split view, named `id` for the tests: a stack of one page, on `ground`, with no header, which
/// scrolls on its own and whose `content` grows to its height at least.
fn page(id: &str, ground: AdaptiveColor, content: View) -> NavStack {
    nav_stack().child(
        nav_page().header_visible(false).child(
            scroll()
                .test_id(id)
                .flex_1()
                .bg(ground)
                .text_color(colour(|theme| theme.text))
                .child(content),
        ),
    )
}

#[cfg(test)]
mod tests;
