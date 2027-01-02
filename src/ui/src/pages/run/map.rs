//! The map of the open run's workflow, with the run on it.

use nsh_core::prelude::*;

use crate::components::{self, Viewed};
use crate::store;

/// The map of the open run's workflow, with the run on it: made again only when that workflow changes or another run
/// opens, so that the train slides while the run goes from state to state. What the user did with it is in `viewed`.
/// Nothing while the store lacks the workflow.
pub(crate) fn map(viewed: Viewed) -> impl IntoElement {
    let workflow = computed(|| {
        let run = store::open_run()?;

        Some((run.name, store::workflow(&run.workflow)?))
    });

    dynamic(move || {
        workflow.with(|workflow| {
            workflow
                .as_ref()
                .map(|(_, workflow)| components::map(workflow, store::open_run, viewed))
        })
    })
}

#[cfg(test)]
mod tests;
