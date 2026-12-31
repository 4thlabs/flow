//! The shell of the UI, with no logic of a page: at the top, the mark, the search and the places taken, then the line
//! of the stream; below, the list of the runs and, beside it, the open run. On a narrow screen, the runs come first,
//! then the run.

use nsh_core::LineHeight;
use nsh_core::prelude::*;

use crate::components::{places, search, stream};
use crate::pages::{list, run};
use crate::theme::colour;

/// The width that the list of the runs takes, and the one that the open run takes beside it: the row holds both on a
/// window as wide as both, and wraps the run below the runs on a narrower one.
const LIST: f32 = 290.0;
const RUN: f32 = 640.0;

/// The shell, on what the store holds. Nothing in it changes flow: opening a run only reads, so all of it works while
/// the stream is lost.
pub(crate) fn shell() -> impl IntoElement {
    // What is typed in the search, which the list alone reads: the view's own, not flow's.
    let typed = signal(String::new());

    view()
        .flex_1()
        .bg(colour(|theme| theme.ground))
        .text_color(colour(|theme| theme.text))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_y(px(12.0))
                .gap_x(px(28.0))
                .px(px(24.0))
                .py(px(14.0))
                .border_b_1()
                .border_b_color(colour(|theme| theme.line))
                .child(
                    text("flow")
                        .text_size(px(28.0))
                        .line_height(LineHeight::Multiple(1.0))
                        .font_weight(FontWeight::EXTRA_BOLD),
                )
                .child(search(typed))
                .child(places()),
        )
        .child(stream())
        // On a narrow screen the run comes below the runs, so the two scroll together. The row grows to the window's
        // height at least. Side by side, their line stretches to it, as a wrapping row of CSS does, so that the column
        // of the runs and its line reach the bottom; one above the other, each line keeps its height, so that the run
        // comes just below the runs.
        .child(
            scroll().flex_1().child(
                view()
                    .flex_grow(1.0)
                    .flex_row()
                    .flex_wrap()
                    .style_when(
                        move || window().width >= px(LIST + RUN),
                        |style| style.content_stretch(),
                    )
                    .items_stretch()
                    .child(
                        list(typed)
                            .basis(px(LIST))
                            .flex_grow(1.0)
                            .flex_shrink(1.0)
                            .min_w(px(0.0)),
                    )
                    .child(
                        view()
                            .basis(px(RUN))
                            .flex_grow(999.0)
                            .flex_shrink(1.0)
                            .min_w(px(0.0))
                            .child(run()),
                    ),
            ),
        )
}

#[cfg(test)]
mod tests;
