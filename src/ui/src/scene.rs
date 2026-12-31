//! What the tests give the UI: made-up runs and workflows, and a scene that draws the shell on them, as the stream would
//! give them.

use flow_api::{
    Parallel, Run, Status, Theme, WorkflowAsk, WorkflowDetail, WorkflowState, WorkflowTask,
    WorkflowTransition,
};
use nsh_base::button;
use nsh_core::element::{AnyValue, NoEvent, PropError, PropSpec, Props, Slot, TsTypes};
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root_with};

use crate::components::map;
use crate::shell::shell;
use crate::store::{self, Feed};

/// A made-up run of flow.
pub(crate) fn run(name: &str, subject: &str, status: Status) -> Run {
    Run {
        name: name.to_owned(),
        workflow: "review".to_owned(),
        repo: "4thlabs/flow".to_owned(),
        subject: subject.to_owned(),
        state: "write".to_owned(),
        status,
        since: "2026-12-23T10:04:05Z".to_owned(),
    }
}

/// A state of a made-up workflow: its name, its task, and its ways out, each `(id, to)`.
type MadeUpState<'a> = (&'a str, Option<&'a str>, &'a [(&'a str, &'a str)]);

/// A made-up workflow named `name` that starts at `first`, from its states, and its tasks, each with the tasks that it
/// may ask.
fn detail(
    name: &str,
    first: &str,
    states: &[MadeUpState],
    tasks: &[(&str, &[&str])],
) -> WorkflowDetail {
    WorkflowDetail {
        name: name.to_owned(),
        description: String::new(),
        first: first.to_owned(),
        states: states
            .iter()
            .map(|&(state, task, next)| WorkflowState {
                name: state.to_owned(),
                task: task.map(str::to_owned),
                agent: task.map(|_| "agent".to_owned()),
                next: next
                    .iter()
                    .map(|&(id, to)| WorkflowTransition {
                        id: id.to_owned(),
                        guard: None,
                        to: to.to_owned(),
                    })
                    .collect(),
            })
            .collect(),
        tasks: tasks
            .iter()
            .map(|&(task, asks)| WorkflowTask {
                name: task.to_owned(),
                agent: "agent".to_owned(),
                asks: asks
                    .iter()
                    .map(|&asked| WorkflowAsk {
                        task: asked.to_owned(),
                        times: 1,
                    })
                    .collect(),
                about: None,
            })
            .collect(),
        agents: Vec::new(),
        lets: Vec::new(),
    }
}

/// The workflow of the made-up runs: a way that skips a state, a way back, a state off the line, and a station with
/// three stops.
pub(crate) fn workflow() -> WorkflowDetail {
    detail(
        "review",
        "plan",
        &[
            (
                "plan",
                Some("plan"),
                &[("written", "write"), ("small", "check")],
            ),
            (
                "write",
                Some("write"),
                &[("done", "check"), ("blocked", "wait")],
            ),
            (
                "check",
                Some("check"),
                &[("good", "merged"), ("findings", "write")],
            ),
            ("wait", Some("wait"), &[("unblocked", "write")]),
            ("merged", None, &[]),
        ],
        &[
            ("plan", &[]),
            ("write", &["design", "search", "advise"]),
            ("check", &[]),
            ("wait", &[]),
            ("design", &[]),
            ("search", &[]),
            ("advise", &[]),
        ],
    )
}

/// A made-up workflow named `row` of `count` states in a row, `step-1` to `step-<count>`, with no task.
pub(crate) fn row(count: usize) -> WorkflowDetail {
    let name = |i: usize| format!("step-{i}");
    let mut workflow = detail("row", &name(1), &[], &[]);

    workflow.states = (1..=count)
        .map(|i| WorkflowState {
            name: name(i),
            task: None,
            agent: None,
            next: (i < count)
                .then(|| WorkflowTransition {
                    id: format!("on-{i}"),
                    guard: None,
                    to: name(i + 1),
                })
                .into_iter()
                .collect(),
        })
        .collect();

    workflow
}

/// A run of each group, mixed, and two that wait for the user.
pub(crate) fn runs() -> Vec<Run> {
    let paused = Status::Paused {
        why: "a limit of the API".to_owned(),
    };

    vec![
        run("flow-1", "#1", Status::Ended),
        run("flow-2", "#2", Status::Working),
        run("flow-3", "#3", Status::Asking),
        run("flow-4", "#4", Status::Queued),
        run("flow-5", "#5", paused),
        run("api-6", "fix-login", Status::Stopped),
    ]
}

/// What the store is given, as the stream would give it: by default, no run, no place, and a stream not answered.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SceneProps {
    pub(crate) runs: Vec<Run>,
    pub(crate) parallel: Option<Parallel>,
    pub(crate) feed: Feed,
    /// The runs that the button `Change the runs` gives the store, as the stream would: no button without them. The
    /// test thread cannot reach the engine's signals, so a press is its way in.
    pub(crate) then: Option<Vec<Run>>,
    /// The workflows of the runs, as flow gives them.
    pub(crate) workflows: Vec<WorkflowDetail>,
    /// A workflow whose map is drawn alone in place of the shell, with no run.
    pub(crate) alone: Option<WorkflowDetail>,
}

/// Props that only the test sets, from Rust: no JS sees the scene.
impl Props for SceneProps {
    fn spec(_: &mut TsTypes) -> Vec<PropSpec> {
        Vec::new()
    }

    fn initial() -> Self {
        Self::default()
    }

    fn set(&mut self, _: &str, _: Option<AnyValue>) -> Result<bool, PropError> {
        Ok(false)
    }

    fn set_slot(&mut self, _: &str, _: Option<Slot>) -> bool {
        false
    }

    fn set_children(&mut self, _: Children) -> bool {
        false
    }
}

/// The shell, drawn with the theme of flow, on what the test gives the store, and the button that changes the runs; or
/// the map of a workflow alone.
pub(crate) struct Scene;

impl Component for Scene {
    type Props = SceneProps;
    type Event = NoEvent;

    fn view(props: SceneProps, _: Scope<NoEvent>) -> impl IntoElement {
        provide_context(Theme::default());

        if let Some(workflow) = props.alone {
            return map(&workflow).into_element();
        }

        store::set_runs(props.runs);
        store::set_workflows(props.workflows);

        if let Some(parallel) = props.parallel {
            store::set_parallel(parallel);
        }

        store::set_feed(props.feed);

        let Some(then) = props.then else {
            return shell().into_element();
        };

        view()
            .flex_1()
            .child(shell())
            .child(
                button()
                    .accessibility_label("Change the runs")
                    .on_press(move |_: &()| store::set_runs(then.clone()))
                    .child(text("Change the runs")),
            )
            .into_element()
    }
}

/// The scene on a headless engine, with `props`, in a window of the size of the mock-up.
pub(crate) fn start(props: SceneProps) -> Headless {
    let root = windowed_root_with::<Scene>(move || props.clone());

    let mut config = EngineConfig::new(root);

    // The size of the mock-up: the runs and the open run side by side.
    config.viewport = size(px(1440.0), px(1080.0));

    Headless::start(config).expect("the scene starts")
}
