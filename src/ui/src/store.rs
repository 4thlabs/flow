//! The state of the UI that flow gives, and the run open in it. Its signal stays private: the views read and change it
//! through these functions, which track it where they are read. A global is per surface, so each test has its own.

use flow_api::{Parallel, Run, WorkflowDetail};
use nsh_core::prelude::*;

/// Where the stream of the runs is. The UI's own: flow does not send it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Feed {
    /// The stream is not answered yet, or the runs not read yet.
    #[default]
    Connecting,
    /// The runs are read, and their changes come.
    Live,
    /// The stream failed, for this reason: it is called again after a wait.
    Lost(String),
}

/// The runs as flow gives them, the workflows they follow, its places, where their stream is, and the name of the run
/// open.
#[derive(Debug, Clone, Default)]
struct Store {
    runs: Vec<Run>,
    workflows: Vec<WorkflowDetail>,
    parallel: Option<Parallel>,
    feed: Feed,
    opened: Option<String>,
}

fn store() -> Signal<Store> {
    global::<Store>()
}

/// The runs, in the order flow gives them.
pub(crate) fn runs() -> Vec<Run> {
    store().with(|store| store.runs.clone())
}

/// The workflow named `name`, or none while flow has not given it.
pub(crate) fn workflow(name: &str) -> Option<WorkflowDetail> {
    store().with(|store| {
        store
            .workflows
            .iter()
            .find(|workflow| workflow.name == name)
            .cloned()
    })
}

/// The places of flow, or none while it has not said them.
pub(crate) fn parallel() -> Option<Parallel> {
    store().with(|store| store.parallel)
}

/// Where the stream of the runs is.
pub(crate) fn feed() -> Feed {
    store().with(|store| store.feed.clone())
}

/// The run open, or none: none either once it has left the runs, so that a run that leaves the list closes.
pub(crate) fn open_run() -> Option<Run> {
    store().with(|store| {
        let name = store.opened.as_deref()?;

        store.runs.iter().find(|run| run.name == name).cloned()
    })
}

/// Opens the run named `name`. Opening only reads, so it works while the stream is lost.
pub(crate) fn open(name: String) {
    store().update(|store| store.opened = Some(name));
}

/// Sets the runs, as flow gives them.
pub(crate) fn set_runs(runs: Vec<Run>) {
    store().update(|store| store.runs = runs);
}

/// Sets the run `name` as flow gives it, in the order of the names, as flow gives the runs: `None` takes it out of the
/// runs.
pub(crate) fn set_run(name: &str, run: Option<Run>) {
    store().update(|store| {
        let found = store
            .runs
            .binary_search_by(|known| known.name.as_str().cmp(name));

        match (found, run) {
            (Ok(at), Some(run)) => store.runs[at] = run,
            (Ok(at), None) => {
                store.runs.remove(at);
            }
            (Err(at), Some(run)) => store.runs.insert(at, run),
            (Err(_), None) => {}
        }
    });
}

/// Sets a workflow as flow gives it: it replaces the one of its name, or is added.
pub(crate) fn set_workflow(workflow: WorkflowDetail) {
    store().update(|store| {
        match store
            .workflows
            .iter_mut()
            .find(|known| known.name == workflow.name)
        {
            Some(known) => *known = workflow,
            None => store.workflows.push(workflow),
        }
    });
}

/// Sets the places of flow.
pub(crate) fn set_parallel(parallel: Parallel) {
    store().update(|store| store.parallel = Some(parallel));
}

/// Sets where the stream of the runs is.
pub(crate) fn set_feed(feed: Feed) {
    store().update(|store| store.feed = feed);
}
