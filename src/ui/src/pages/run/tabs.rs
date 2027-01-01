//! The tabs of the open run, under its map, and the one that is open below them, as wide as the column.

use nsh_core::prelude::*;

use super::changes::changes;
use super::findings::findings;
use super::story::story;
use crate::{look, store};

/// A tab of the open run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    /// What its journal tells, entry by entry.
    Story,
    /// What its branch changes.
    Changes,
    /// What its reports told, point by point.
    Findings,
}

/// The tabs, in their order, each with its name.
const TABS: [(Tab, &str); 3] = [
    (Tab::Story, "Story"),
    (Tab::Changes, "Changes"),
    (Tab::Findings, "Findings"),
];

/// The tabs, then the open one, down to the bottom of the column: nothing while no run is open. Another run keeps the
/// tab that is open. Only that one is made, once for a run, and what it reads of flow on its own, it reads only while
/// `is_seen`.
pub(super) fn tabs(is_seen: Memo<bool>) -> impl IntoElement {
    let open = signal(TABS[0].0);
    let name = computed(|| store::open_run().map(|run| run.name));
    let is_open = computed(move || name.with(Option::is_some));

    when(
        move || is_open.get(),
        move || {
            let row = TABS
                .iter()
                .fold(look::parts("The run"), |row, &(tab, label)| {
                    row.child(
                        look::part(label, move || open.get() == tab)
                            .on_press(move |_: &()| open.set(tab)),
                    )
                });

            view()
                .flex_grow(1.0)
                .mx(px(-look::MARGIN))
                .mb(px(-look::MARGIN))
                .child(row)
                .child(dynamic(move || {
                    let tab = open.get();

                    // A tab is made again for another run alone: it follows a change of its own run by itself.
                    name.with(|_| ());
                    untracked(move || {
                        store::open_run().map(|run| match tab {
                            Tab::Story => story(),
                            Tab::Changes => changes(run, is_seen),
                            Tab::Findings => findings(run, is_seen),
                        })
                    })
                }))
        },
    )
}
