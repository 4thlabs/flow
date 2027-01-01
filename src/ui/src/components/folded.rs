//! A region that folds, on nsh's `Collapsible`, under the button that shows it.

use nsh_base::{CollapsibleElement, collapsible};
use nsh_core::prelude::*;

use crate::look;

/// `content`, folded at first under a button that says `what` it holds, then what a press does: `<what>: press to show
/// it.`, or `... to fold it.` once it is shown.
pub(crate) fn folded(
    what: impl Fn() -> String + 'static,
    content: impl IntoElement,
) -> CollapsibleElement {
    let open = signal(false);
    let label = move || {
        let press = if open.get() { "fold" } else { "show" };

        format!("{}: press to {press} it.", what())
    };

    collapsible().open(open).content(content).child(
        look::fold(label)
            .expanded(move || Some(open.get()))
            .on_press(move |_: &()| open.update(|open| *open = !*open)),
    )
}
