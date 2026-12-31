//! The map of the open run's workflow, under its heading.

use nsh_core::prelude::*;

use crate::{components, store};

/// The map of the open run's workflow, drawn again only when that workflow changes, not at each change of the run:
/// nothing while the store lacks it.
pub(crate) fn map() -> impl IntoElement {
    let workflow = computed(|| store::open_run().and_then(|run| store::workflow(&run.workflow)));

    dynamic(move || workflow.with(|workflow| workflow.as_ref().map(components::map)))
}

#[cfg(test)]
mod tests;
