//! The row of a run in the list.

use flow_api::{Run, Status};
use nsh_base::ColumnVisibility;
use nsh_core::prelude::*;

use crate::clock;
use crate::look;
use crate::runs::{Group, age, called, doing, tone};
use crate::store;
use crate::theme::colour;

/// A run, which a press opens: the mark of its status, in its tone, a dot while it works and a ring otherwise, then what it is called, its name and for how long it is in its
/// status, or, while it works, at the task of its state, then what it does, in `attention` while it waits. A press
/// shows the open run alone in `column`, on a compact window.
pub(super) fn row(run: ReadSignal<Run>, column: Signal<ColumnVisibility>) -> impl IntoElement {
    let name = run.with_untracked(|run| run.name.clone());
    let is_open = {
        let name = name.clone();

        move || store::open_run().is_some_and(|open| open.name == name)
    };
    let waits = move || run.with(|run| Group::of(&run.status) == Group::Waits);
    let (quiet, attention) = (colour(|theme| theme.quiet), colour(|theme| theme.attention));

    look::row(is_open)
        .accessibility_label(move || {
            let label = run.with(|run| format!("{}, {}", run.name, doing(run)));

            Some(SharedString::from(label))
        })
        .on_press(move |_: &()| {
            store::open(name.clone());
            column.set(ColumnVisibility::DetailOnly);
        })
        .flex_row()
        .items_start()
        .gap(px(10.0))
        .child(dynamic(move || {
            let (ink, filled) = run.with(|run| (tone(&run.status), run.status == Status::Working));

            look::dot(colour(ink), filled).test_id("mark").mt(px(5.0))
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(
                    text(move || run.with(|run| called(run).to_owned()))
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    view()
                        .flex_row()
                        .justify_between()
                        .gap(px(8.0))
                        .text_size(px(13.0))
                        .text_color(quiet)
                        .child(text(move || run.with(|run| run.name.clone())))
                        .child(
                            text(move || {
                                run.with(|run| age(&run.since, clock::now_ms()))
                                    .unwrap_or_default()
                            })
                            .whitespace_nowrap()
                            .flex_shrink(0.0),
                        ),
                )
                .child(
                    text(move || run.with(doing))
                        .text_size(px(14.0))
                        .text_color(move || if waits() { attention } else { quiet }),
                ),
        )
}
