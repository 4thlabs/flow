//! The card of a run in the list.

use flow_api::Run;
use nsh_base::{ColumnVisibility, button};
use nsh_core::prelude::*;

use crate::clock;
use crate::runs::{Group, age, called, doing};
use crate::store;
use crate::theme::colour;

/// A run, which a press opens: its name and for how long it is in its status, or, while it works, at the task of its
/// state, what it is called, and what it does. Its edge is in `attention` while its group waits, and in `text` while it is
/// the open one. A press shows the open run alone in `column`, on a compact window.
pub(crate) fn card(run: ReadSignal<Run>, column: Signal<ColumnVisibility>) -> impl IntoElement {
    let name = run.with_untracked(|run| run.name.clone());
    let is_open = {
        let name = name.clone();

        move || store::open_run().is_some_and(|open| open.name == name)
    };
    let waits = move || run.with(|run| Group::of(&run.status) == Group::Waits);
    let (panel, selected) = (colour(|theme| theme.panel), colour(|theme| theme.selected));
    let (text_ink, attention) = (colour(|theme| theme.text), colour(|theme| theme.attention));
    let ground = {
        let is_open = is_open.clone();

        move || if is_open() { selected } else { panel }
    };
    let edge = {
        let is_open = is_open.clone();

        move || match (is_open(), waits()) {
            (true, _) => text_ink,
            (false, true) => attention,
            (false, false) => panel,
        }
    };

    button()
        .selected(is_open)
        .accessibility_label(move || {
            let label = run.with(|run| format!("{}, {}", run.name, doing(run)));

            Some(SharedString::from(label))
        })
        .on_press(move |_: &()| {
            store::open(name.clone());
            column.set(ColumnVisibility::DetailOnly);
        })
        .px(px(16.0))
        .py(px(14.0))
        .gap(px(3.0))
        .rounded(px(12.0))
        .border_2()
        .border_color(edge)
        .bg(ground)
        .active(|style| style.opacity(0.85))
        .child(
            view()
                .flex_row()
                .justify_between()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(move || run.with(|run| run.name.clone()))
                        .text_size(px(18.0))
                        .font_weight(FontWeight::EXTRA_BOLD),
                )
                .child(
                    text(move || {
                        run.with(|run| age(&run.since, clock::now_ms()))
                            .unwrap_or_default()
                    })
                    .text_size(px(14.0))
                    .whitespace_nowrap()
                    .flex_shrink(0.0)
                    .text_color(colour(|theme| theme.quiet)),
                ),
        )
        .child(text(move || run.with(|run| called(run).to_owned())).text_size(px(15.0)))
        .child(
            text(move || run.with(doing))
                .text_size(px(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(move || if waits() { attention } else { text_ink }),
        )
}
