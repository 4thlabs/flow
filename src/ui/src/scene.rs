//! What the tests give the UI: made-up runs and workflows, and a scene that draws the shell on them, as the stream
//! would give them.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use flow_api::{
    Api, ApiClient, Colour, Page, PageServices, Parallel, Run, Status, Theme, WorkflowAsk,
    WorkflowDetail, WorkflowState, WorkflowSummary, WorkflowTask, WorkflowTransition,
    WorkflowsServer,
};
use nsh_base::button;
use nsh_core::element::{AnyValue, NoEvent, PropError, PropSpec, Props, Slot, TsTypes};
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root_with};
use quoll::{Authenticate, Bearer, Error, Response, client, server};

use crate::act::Caller;
use crate::components::map;
use crate::fonts;
use crate::shell::shell;
use crate::store::{self, Feed};

/// A colour of the theme as the screen gives it, `0xRRGGBBAA`.
pub(crate) fn packed(colour: Colour) -> u32 {
    let [red, green, blue] = colour.rgb();

    u32::from_be_bytes([red, green, blue, u8::MAX])
}

/// A made-up run of flow, with no title.
pub(crate) fn run(name: &str, subject: &str, status: Status) -> Run {
    Run {
        name: name.to_owned(),
        workflow: "review".to_owned(),
        repo: "4thlabs/flow".to_owned(),
        subject: subject.to_owned(),
        title: None,
        state: "write".to_owned(),
        status,
        since: "2026-12-23T10:04:05Z".to_owned(),
        asked: None,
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
        points: Vec::new(),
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

/// A run of each group, mixed, and two that wait for the user: all of `4thlabs/flow` but the last, of `4thlabs/api`.
/// Two have a title, and the others none.
pub(crate) fn runs() -> Vec<Run> {
    let paused = Status::Paused {
        why: "a limit of the API".to_owned(),
    };

    vec![
        run("flow-1", "#1", Status::Ended),
        Run {
            title: Some("The runs as light rows".to_owned()),
            ..run("flow-2", "#2", Status::Working)
        },
        Run {
            title: Some("The workflow as a metro map".to_owned()),
            ..run("flow-3", "#3", Status::Asking)
        },
        run("flow-4", "#4", Status::Queued),
        run("flow-5", "#5", paused),
        Run {
            repo: "4thlabs/api".to_owned(),
            ..run("api-6", "fix-login", Status::Stopped)
        },
    ]
}

/// What the store is given, as the stream would give it: by default, no run, no place, and a stream not answered.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SceneProps {
    pub(crate) runs: Vec<Run>,
    pub(crate) parallel: Option<Parallel>,
    pub(crate) feed: Feed,
    /// The runs that the button `Change the runs` gives the store, as the stream would, one after the other at each
    /// press: no button without them. The test thread cannot reach the engine's signals, so a press is its way in.
    pub(crate) then: Vec<Vec<Run>>,
    /// The workflows of the runs, as flow gives them.
    pub(crate) workflows: Vec<WorkflowDetail>,
    /// A workflow whose map is drawn alone in place of the shell, with no run.
    pub(crate) alone: Option<WorkflowDetail>,
    /// Whether the button `Register the fonts` is there, which registers the fonts of the UI as the app does at its
    /// start: until it is pressed, the text is in the platform's font.
    pub(crate) fonts: bool,
    /// What flow lists of its workflows, for the page of the workflows. Given, the client calls a made-up flow that
    /// serves them alone, by the routes of `Workflows`; else `address`.
    pub(crate) listed: Option<Vec<WorkflowSummary>>,
    /// The address of the flow that the client calls when no workflows are listed: by default one where nothing
    /// answers, so that a call fails as when flow cannot be reached.
    pub(crate) address: Option<String>,
    /// Whether the made-up flow refuses each call that lists them, in order: past the last, it lists them.
    pub(crate) refuses: Vec<bool>,
    /// Whether a button `Change the stream` cuts the stream, and gives it back, at each press. It never takes the focus,
    /// as a cut does not.
    pub(crate) cuts: bool,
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

/// The shell, drawn with the theme of flow, on what the test gives the store, or the map of a workflow alone; and the
/// buttons that change it and register the fonts, when the test asks for them. Its client calls the made-up flow of the
/// workflows listed, where any other route is not found, else the address given.
pub(crate) struct Scene;

impl Component for Scene {
    type Props = SceneProps;
    type Event = NoEvent;

    fn view(props: SceneProps, _: Scope<NoEvent>) -> impl IntoElement {
        let address = props.address;

        provide_context(Theme::default());
        provide_context(Caller::here(props.listed.map_or_else(
            move || {
                client::builder()
                    .build::<Api>(address.as_deref().unwrap_or("http://127.0.0.1:9"))
                    .expect("an address")
            },
            |listed| listing(listed, props.refuses),
        )));

        let content = if let Some(workflow) = props.alone {
            map(&workflow, || None).into_element()
        } else {
            store::set_runs(props.runs);

            for workflow in props.workflows {
                store::set_workflow(workflow);
            }

            if let Some(parallel) = props.parallel {
                store::set_parallel(parallel);
            }

            store::set_feed(props.feed);
            shell().into_element()
        };
        // How many changes were given.
        let given = signal(0);
        let then = props.then;
        let changes = (!then.is_empty()).then(|| {
            button()
                .accessibility_label("Change the runs")
                .on_press(move |_: &()| {
                    let next = given.get_untracked();

                    if let Some(runs) = then.get(next) {
                        store::set_runs(runs.clone());
                        given.set(next + 1);
                    }
                })
                .child(text("Change the runs"))
        });
        let cuts = props.cuts.then(|| {
            button()
                .accessibility_label("Change the stream")
                .focusable(false)
                .on_press(|_: &()| {
                    store::set_feed(match store::feed() {
                        Feed::Live => Feed::Lost("the test cut it".to_owned()),
                        _ => Feed::Live,
                    });
                })
                .child(text("Change the stream"))
        });
        let register = props.fonts.then(|| {
            button()
                .accessibility_label("Register the fonts")
                .on_press(|_: &()| fonts::register())
                .child(text("Register the fonts"))
        });

        view()
            .flex_1()
            .child(content)
            .children(changes)
            .children(cuts)
            .children(register)
            .into_element()
    }
}

/// The made-up flow of a scene: it lists the workflows it is given, unless `refuses` says it refuses the call, and
/// shows none of them.
#[derive(Debug, Clone)]
struct Listed {
    workflows: Vec<WorkflowSummary>,
    refuses: Arc<Mutex<VecDeque<bool>>>,
}

/// The routes of `Workflows` take the token with no need of it: any token is the user's.
impl Authenticate<Bearer> for Listed {
    type Caller = ();

    async fn authenticate(&self, _: String) -> quoll::Result<()> {
        Ok(())
    }
}

impl WorkflowsServer for Listed {
    async fn list(&self, _: Option<&()>) -> quoll::Result<Response<Vec<WorkflowSummary>>> {
        let refused = self
            .refuses
            .lock()
            .expect("no call panics with the answers")
            .pop_front();

        if refused == Some(true) {
            return Err(Error::internal("the workflows cannot be read yet"));
        }

        Ok(Response::new(self.workflows.clone()))
    }

    async fn show(
        &self,
        _: Option<&()>,
        workflow: String,
    ) -> quoll::Result<Response<WorkflowDetail>> {
        Err(Error::not_found(format!("no workflow {workflow:?} here")))
    }
}

/// The client of a made-up flow that lists `workflows`, unless `refuses` says it refuses the call, by the routes of
/// `Page`, served in the process with no port: the client keeps it.
fn listing(workflows: Vec<WorkflowSummary>, refuses: Vec<bool>) -> ApiClient {
    let served = server::builder()
        .in_process(Page::router(PageServices {
            workflows: Listed {
                workflows,
                refuses: Arc::new(Mutex::new(refuses.into())),
            },
        }))
        .expect("a runtime for the made-up flow");

    client::builder()
        .build::<Api>(&served)
        .expect("a client of the made-up flow")
}

/// The engine's settings for the scene with `props`, in a window `width` wide and as high as the mock-up: 1440 is the
/// width of the mock-up, and 480 one of a phone.
pub(crate) fn config(width: f32, props: SceneProps) -> EngineConfig {
    let root = windowed_root_with::<Scene>(move || props.clone());
    let mut config = EngineConfig::new(root);

    config.viewport = size(px(width), px(960.0));
    // A page, in a browser: the headless engine is an iOS by default, whose split view is the system's.
    config.environment.os = Os::Web;
    config.environment.idiom = Idiom::Desktop;
    config
}

/// The scene on a headless engine, in a window `width` wide, with `props`.
pub(crate) fn start(width: f32, props: SceneProps) -> Headless {
    Headless::start(config(width, props)).expect("the scene starts")
}
