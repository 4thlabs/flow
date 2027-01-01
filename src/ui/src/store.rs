//! The state of the UI that flow gives, and the run open in it. Its signals stay private: the views read and change it
//! through these functions, which track it where they are read. Each part is a signal of its own, written only when its
//! value changes, so that what reads a part runs again only when that part does: a change of a run moves neither the
//! places, nor the stream, nor the workflows. A global is per surface, so each test has its own.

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

/// The runs, in the order flow gives them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Runs(Vec<Run>);

/// The workflows that the runs follow, as flow gives them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Workflows(Vec<WorkflowDetail>);

/// The places of flow, none while it has not said them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Places(Option<Parallel>);

/// Where the stream is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Stream(Feed);

/// The name of the run open, and that run among the runs, none once it has left them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Opened {
    name: Option<String>,
    run: Option<Run>,
}

/// Writes the part `value`, when it is another one than the part holds: an equal one notifies no one.
fn write<G: PartialEq + Default + 'static>(value: G) {
    let part = global::<G>();

    if part.with_untracked(|now| *now != value) {
        part.set(value);
    }
}

/// The runs, in the order flow gives them.
pub(crate) fn runs() -> Vec<Run> {
    global::<Runs>().with(|runs| runs.0.clone())
}

/// The workflow named `name`, or none while flow has not given it.
pub(crate) fn workflow(name: &str) -> Option<WorkflowDetail> {
    global::<Workflows>().with(|workflows| {
        workflows
            .0
            .iter()
            .find(|workflow| workflow.name == name)
            .cloned()
    })
}

/// The places of flow, or none while it has not said them.
pub(crate) fn parallel() -> Option<Parallel> {
    global::<Places>().with(|places| places.0)
}

/// Where the stream of the runs is.
pub(crate) fn feed() -> Feed {
    global::<Stream>().with(|stream| stream.0.clone())
}

/// The run open, or none: none either once it has left the runs, so that a run that leaves the list closes.
pub(crate) fn open_run() -> Option<Run> {
    global::<Opened>().with(|opened| opened.run.clone())
}

/// Opens the run named `name`. Opening only reads, so it works while the stream is lost.
pub(crate) fn open(name: String) {
    opened(Some(name));
}

/// Keeps the run named `name` open, as the runs now have it.
fn opened(name: Option<String>) {
    let run = name.as_deref().and_then(|name| {
        global::<Runs>().with_untracked(|runs| runs.0.iter().find(|run| run.name == name).cloned())
    });

    write(Opened { name, run });
}

/// Sets the runs, as flow gives them.
pub(crate) fn set_runs(runs: Vec<Run>) {
    write(Runs(runs));
    opened(global::<Opened>().with_untracked(|opened| opened.name.clone()));
}

/// Sets the run `name` as flow gives it, in the order of the names, as flow gives the runs: `None` takes it out of the
/// runs.
pub(crate) fn set_run(name: &str, run: Option<Run>) {
    let mut runs = global::<Runs>().with_untracked(|runs| runs.0.clone());
    let found = runs.binary_search_by(|known| known.name.as_str().cmp(name));

    match (found, run) {
        (Ok(at), Some(run)) => runs[at] = run,
        (Ok(at), None) => {
            runs.remove(at);
        }
        (Err(at), Some(run)) => runs.insert(at, run),
        (Err(_), None) => return,
    }

    set_runs(runs);
}

/// Sets a workflow as flow gives it: it replaces the one of its name, or is added.
pub(crate) fn set_workflow(workflow: WorkflowDetail) {
    let mut workflows = global::<Workflows>().with_untracked(|workflows| workflows.0.clone());

    match workflows
        .iter_mut()
        .find(|known| known.name == workflow.name)
    {
        Some(known) => *known = workflow,
        None => workflows.push(workflow),
    }

    write(Workflows(workflows));
}

/// Sets the places of flow.
pub(crate) fn set_parallel(parallel: Parallel) {
    write(Places(Some(parallel)));
}

/// Sets where the stream of the runs is.
pub(crate) fn set_feed(feed: Feed) {
    write(Stream(feed));
}
