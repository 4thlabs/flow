//! The state of the UI that flow gives, and the run open in it. Its signals stay private: the views read and change it
//! through these functions, which track it where they are read. Each part is a signal of its own, written only when its
//! value changes, so that what reads a part runs again only when that part does: a change of a run moves neither the
//! places, nor the stream, nor the workflows. A global is per surface, so each test has its own.

use std::collections::BTreeMap;

use flow_api::{Entry, Parallel, Run, RunDetail, WorkflowDetail};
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

/// How many changes of each run of the runs the stream told, by its name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Told(BTreeMap<String, u64>);

/// The workflows that the runs follow, as flow gives them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Workflows(Vec<WorkflowDetail>);

/// The places of flow, none while it has not said them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Places(Option<Parallel>);

/// The changes of the places that the user asked flow for: how many, and whether the last one is on its way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Changes {
    asked: u64,
    is_under_way: bool,
}

/// Where the stream is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Stream(Feed);

/// The name of the run open, and that run among the runs, none once it has left them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Opened {
    name: Option<String>,
    run: Option<Run>,
}

/// What flow shows of the run open, with the last report of its agents: none until flow has shown it, nor once it has
/// left the runs.
#[derive(Debug, Clone, Default, PartialEq)]
struct Detail(Option<RunDetail>);

/// The entries read of the journal of a run, in order, with its name: none until some are read.
#[derive(Debug, Clone, Default, PartialEq)]
struct Story(Option<(String, Vec<Entry>)>);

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

/// How many changes of the run `name` the stream told: what a part reads of the run itself, beyond what the stream
/// feeds, is read again once it grows.
pub(crate) fn told(name: &str) -> u64 {
    global::<Told>().with(|told| told.0.get(name).copied().unwrap_or_default())
}

/// The run open as flow shows it, with the last report of its agents: none while flow has not shown it since it opened.
pub(crate) fn open_detail() -> Option<RunDetail> {
    global::<Detail>().with(|detail| detail.0.clone())
}

/// The entries of the journal of the run open that are read, in order: none while nothing is read for it, nor once it
/// has left the runs.
pub(crate) fn open_story() -> Option<Vec<Entry>> {
    let open = open_run()?;

    global::<Story>().with(|story| {
        let (of, entries) = story.0.as_ref()?;

        (*of == open.name).then(|| entries.clone())
    })
}

/// The first and the last `n` of the entries read of the journal of the run `name`, `(1, 0)` when it has none: none
/// while nothing is read for it.
pub(crate) fn story_ends(name: &str) -> Option<(i64, i64)> {
    global::<Story>().with_untracked(|story| {
        let (_, entries) = story.0.as_ref().filter(|(of, _)| of == name)?;
        let first = entries.first().map_or(1, |entry| entry.n);
        let last = entries.last().map_or(0, |entry| entry.n);

        Some((first, last))
    })
}

/// Opens the run named `name`. Opening only reads, so it works while the stream is lost.
pub(crate) fn open(name: String) {
    opened(Some(name));
}

/// Keeps the run named `name` open, as the runs now have it. What flow showed of a run goes when another one opens, or
/// when it leaves the runs: opened again, it shows nothing old, such as a question answered meanwhile.
fn opened(name: Option<String>) {
    let run = name.as_deref().and_then(|name| {
        global::<Runs>().with_untracked(|runs| runs.0.iter().find(|run| run.name == name).cloned())
    });

    let stays = run.is_some() && global::<Opened>().with_untracked(|opened| opened.name == name);

    if !stays {
        write(Detail::default());
    }

    write(Opened { name, run });
}

/// Sets the runs, as flow gives them. Each one may have changed while the stream was lost, so each is told changed.
pub(crate) fn set_runs(runs: Vec<Run>) {
    let before = global::<Told>().with_untracked(|told| told.0.clone());
    // A run that left loses its count: the same name, come back, is another run.
    let told = runs.iter().map(|run| {
        let count = before.get(&run.name).copied().unwrap_or_default();

        (run.name.clone(), count + 1)
    });

    write(Told(told.collect()));
    hold(runs);
}

/// Holds `runs`, and the run open as it is among them. The story of a run that has left them goes, so that a later run
/// of the same name reads its own from the beginning.
fn hold(runs: Vec<Run>) {
    let gone = global::<Story>().with_untracked(|story| {
        let of = story.0.as_ref().map(|(of, _)| of);

        of.is_some_and(|of| !runs.iter().any(|run| run.name == *of))
    });

    if gone {
        write(Story::default());
    }

    write(Runs(runs));
    opened(global::<Opened>().with_untracked(|opened| opened.name.clone()));
}

/// Sets the run `name` as flow gives it, in the order of the names, as flow gives the runs, and tells it alone changed:
/// `None` takes it out of the runs.
pub(crate) fn set_run(name: &str, run: Option<Run>) {
    let mut runs = global::<Runs>().with_untracked(|runs| runs.0.clone());
    let mut told = global::<Told>().with_untracked(|told| told.0.clone());
    let found = runs.binary_search_by(|known| known.name.as_str().cmp(name));

    match &run {
        Some(_) => *told.entry(name.to_owned()).or_default() += 1,
        None => {
            told.remove(name);
        }
    }

    match (found, run) {
        (Ok(at), Some(run)) => runs[at] = run,
        (Ok(at), None) => {
            runs.remove(at);
        }
        (Err(at), Some(run)) => runs.insert(at, run),
        (Err(_), None) => return,
    }

    write(Told(told));
    hold(runs);
}

/// Whether the run `name` is the one open, in the runs.
fn is_open(name: &str) -> bool {
    global::<Opened>().with_untracked(|opened| {
        let run = opened.run.as_ref();

        run.is_some_and(|run| run.name == name)
    })
}

/// Keeps `detail`, as flow shows it, when its run is the one open: a late answer for another run shows nothing.
pub(crate) fn set_detail(detail: RunDetail) {
    if is_open(&detail.run.name) {
        write(Detail(Some(detail)));
    }
}

/// Keeps `entries` of the journal of the run `name` among those read, in order and each once, when it is the run open:
/// those of another run go.
pub(crate) fn keep_story(name: &str, entries: Vec<Entry>) {
    if !is_open(name) {
        return;
    }

    let kept = global::<Story>().with_untracked(|story| story.0.clone());
    let mut story = kept
        .filter(|(of, _)| of == name)
        .map_or_else(Vec::new, |(_, story)| story);

    story.extend(entries);
    story.sort_by_key(|entry| entry.n);
    story.dedup_by_key(|entry| entry.n);
    write(Story(Some((name.to_owned(), story))));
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

/// How many changes of the places the user asked flow for, none while one is on its way.
pub(crate) fn changes() -> Option<u64> {
    global::<Changes>().with(|changes| (!changes.is_under_way).then_some(changes.asked))
}

/// Says that a change of the places leaves for flow: one at a time.
pub(crate) fn start_change() {
    global::<Changes>().update(|changes| {
        changes.asked += 1;
        changes.is_under_way = true;
    });
}

/// Says that no change of the places is on its way any more, be it taken, refused, or left with no answer.
pub(crate) fn end_change() {
    let changes = global::<Changes>().get_untracked();

    write(Changes {
        is_under_way: false,
        ..changes
    });
}

/// Sets the places that a read of flow gave. `since` is what [`changes`] said as the read began: when a change was on
/// its way meanwhile, flow may have read them before it, and they are left out. They are read again once it has ended.
pub(crate) fn read_parallel(since: Option<u64>, parallel: Parallel) {
    if since.is_some() && since == untracked(changes) {
        set_parallel(parallel);
    }
}

/// Sets where the stream of the runs is.
pub(crate) fn set_feed(feed: Feed) {
    write(Stream(feed));
}

#[cfg(test)]
mod tests {
    use flow_api::Status;
    use nsh_core::element::{Runtime, create_root};

    use super::*;
    use crate::scene::run;

    #[test]
    fn the_changes_of_each_run_are_counted() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let (owner, ()) = create_root(|| {
            let counts = || (told("flow-1"), told("flow-2"), told("flow-3"));
            let runs = |names: &[&str]| -> Vec<Run> {
                names
                    .iter()
                    .map(|name| run(name, "#1", Status::Working))
                    .collect()
            };

            set_runs(runs(&["flow-1", "flow-2"]));
            assert_eq!(counts(), (1, 1, 0));

            set_run("flow-2", runs(&["flow-2"]).pop());
            set_run("flow-3", runs(&["flow-3"]).pop());
            assert_eq!(counts(), (1, 2, 1));

            // A run that leaves loses its count: the same name, come back, is another run.
            set_run("flow-3", None);
            assert_eq!(counts(), (1, 2, 0));

            set_runs(runs(&["flow-2", "flow-3"]));
            assert_eq!(counts(), (0, 3, 1));
        });

        owner.dispose();
    }

    #[test]
    fn a_read_that_a_change_of_the_places_crosses_is_left_out() {
        let count = |count| Parallel { count, default: 2 };
        let runtime = Runtime::default();
        let _entered = runtime.enter();

        let (owner, ()) = create_root(|| {
            let before = changes();

            read_parallel(before, count(4));
            assert_eq!(parallel(), Some(count(4)));

            // The read began before the change, and ends while it is on its way, then after it.
            start_change();

            read_parallel(before, count(5));
            assert_eq!(parallel(), Some(count(4)));

            // This one began while the change was on its way.
            let during = changes();

            read_parallel(during, count(5));
            assert_eq!(parallel(), Some(count(4)));

            end_change();
            read_parallel(before, count(5));
            read_parallel(during, count(5));
            assert_eq!(parallel(), Some(count(4)));

            read_parallel(changes(), count(5));
            assert_eq!(parallel(), Some(count(5)));
        });

        owner.dispose();
    }
}
