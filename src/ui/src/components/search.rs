//! The search of the runs.

use nsh_core::prelude::*;

use crate::look;

/// The field that finds a run, which writes what is typed in `text`.
pub(crate) fn search(text: Signal<String>) -> impl IntoElement {
    look::field()
        .value(move || text.get())
        .on_change(move |typed: &str| text.set(typed.to_owned()))
        .placeholder("Find a run")
        .label("Find a run")
}
