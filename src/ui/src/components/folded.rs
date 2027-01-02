//! A region that folds, on nsh's `Collapsible`, under the button that shows it.

use std::collections::BTreeSet;

use nsh_base::{CollapsibleElement, collapsible};
use nsh_core::prelude::*;

use crate::look::{self, Fold};

/// What the user opened among the regions that fold of one place, each by its key. The place holds it, and not the
/// region, which nsh makes again as its panel goes elsewhere.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Opened(Signal<BTreeSet<String>>);

impl Opened {
    /// Nothing is open.
    pub(crate) fn new() -> Self {
        Self(signal(BTreeSet::new()))
    }

    /// Whether the region at `key` is open.
    pub(crate) fn has(self, key: &str) -> bool {
        self.0.with(|open| open.contains(key))
    }

    /// Keeps the region at `key` open: it shows, whether it folds or not.
    pub(crate) fn open(self, key: &str) {
        if !self.0.with_untracked(|open| open.contains(key)) {
            self.0.update(|open| {
                open.insert(key.to_owned());
            });
        }
    }

    /// Opens the region at `key`, or folds it.
    pub(crate) fn toggle(self, key: &str) {
        self.0.update(|open| {
            if !open.remove(key) {
                open.insert(key.to_owned());
            }
        });
    }
}

/// `content`, folded as long as `opened` does not hold `key`, a button that says `what` it holds, then what a
/// press does: `<what>: press to show it.`, or `... to fold it.` once it is shown. Its look is the one of `fold`.
pub(crate) fn folded(
    opened: Opened,
    key: String,
    what: impl Fn() -> String + 'static,
    content: impl IntoElement,
    fold: Fold,
) -> CollapsibleElement {
    let open = {
        let key = key.clone();

        computed(move || opened.has(&key))
    };
    let label = move || {
        let press = if open.get() { "fold" } else { "show" };

        format!("{}: press to {press} it.", what())
    };

    collapsible()
        .open(move || open.get())
        .content(content)
        .child(
            look::fold(label, fold)
                .expanded(move || Some(open.get()))
                .on_press(move |_: &()| opened.toggle(&key)),
        )
}
