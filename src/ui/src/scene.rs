//! What the tests give the UI: made-up runs, workflows, changes, kinds of points and reports, and a scene that draws
//! the shell on them, as the stream would give them, or a part alone.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::http::StatusCode;
use axum::routing::get;
use flow_api::{
    Api, ApiClient, ChangedFile, Changes, Colour, Entry, FileChange, Form, Outcome, Page,
    PageServices, Parallel, Point, Report, Run, RunDetail, Said, Status, Theme, What, WorkflowAsk,
    WorkflowDetail, WorkflowKey, WorkflowPoint, WorkflowState, WorkflowSummary, WorkflowTask,
    WorkflowTransition, WorkflowsServer,
};
use nsh_base::button;
use nsh_core::element::{AnyValue, NoEvent, PropError, PropSpec, Props, Slot, TsTypes};
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root_with};
use quoll::{Authenticate, Bearer, Error, Response, client, server};

use crate::act::Caller;
use crate::components::{Opened, Viewed, map};
use crate::fonts;
use crate::live::{self, Reader};
use crate::look;
use crate::pages;
use crate::points::fold;
use crate::shell::{At, shell};
use crate::store::{self, Feed};
use crate::theme::colour;

mod places;
mod zoom;

pub(crate) use places::Places;
pub(crate) use zoom::Zoom;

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
                agent: Some("agent".to_owned()),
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

/// A made-up file of a branch, with its patch.
pub(crate) fn file(
    path: &str,
    change: FileChange,
    added: u32,
    removed: u32,
    patch: Option<String>,
) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        old_path: None,
        change,
        added,
        removed,
        binary: false,
        patch,
    }
}

/// The patch of `path` that adds `added` lines, each its number, after the line `kept`.
pub(crate) fn adding(path: &str, added: u32) -> String {
    let lines: String = (1..=added).map(|n| format!("+line {n}\n")).collect();

    format!(
        "diff --git a/{path} b/{path}\nindex 1111111..2222222 100644\n--- a/{path}\n+++ b/{path}\n@@ -1 +1,{} @@\n kept\n{lines}",
        added + 1
    )
}

/// The changes of a branch: a file added, one removed, one renamed, a binary one, one folded by flow, one long that
/// opens folded, one that the worktree changes again, and a path held in no commit only.
pub(crate) fn changes() -> Changes {
    let removed = "diff --git a/gone.rs b/gone.rs\ndeleted file mode 100644\nindex 3333333..0000000\n--- a/gone.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-fn gone() {}\n";
    let renamed = "diff --git a/old.rs b/new.rs\nsimilarity index 90%\nrename from old.rs\nrename to new.rs\nindex 4444444..5555555 100644\n--- a/old.rs\n+++ b/new.rs\n@@ -1,2 +1,2 @@\n-fn old() {}\n+fn new() {}\n /// A line long enough to be wider than the column of the file that the tab gives it, on a wide window.\n";

    Changes {
        base: "a".repeat(40),
        head: "b".repeat(40),
        files: vec![
            file(
                "added.rs",
                FileChange::Added,
                2,
                0,
                Some(adding("added.rs", 2)),
            ),
            file(
                "gone.rs",
                FileChange::Removed,
                0,
                1,
                Some(removed.to_owned()),
            ),
            ChangedFile {
                old_path: Some("old.rs".to_owned()),
                ..file(
                    "new.rs",
                    FileChange::Renamed,
                    1,
                    1,
                    Some(renamed.to_owned()),
                )
            },
            ChangedFile {
                binary: true,
                ..file("logo.png", FileChange::Added, 0, 0, None)
            },
            file("lock.json", FileChange::Changed, 3_000, 12, None),
            file(
                "long.rs",
                FileChange::Changed,
                450,
                0,
                Some(adding("long.rs", 450)),
            ),
            file(
                "kept.rs",
                FileChange::Changed,
                1,
                0,
                Some(adding("kept.rs", 1)),
            ),
        ],
        uncommitted: vec!["kept.rs".to_owned(), "notes.md".to_owned()],
        left_out: 0,
    }
}

/// Made-up kinds of points, with neutral names: `issue`, with an id, a level and texts, `note`, with no id, and
/// `reply`, which names issues.
pub(crate) fn kinds() -> Vec<WorkflowPoint> {
    let key = |name: &str, required: bool, form: Form| WorkflowKey {
        name: name.to_owned(),
        about: String::new(),
        required,
        form,
    };
    let kind = |name: &str, keys: Vec<WorkflowKey>| WorkflowPoint {
        name: name.to_owned(),
        about: format!("A {name}."),
        keys,
    };
    let levels = Form::OneOf(["big", "some", "small"].map(str::to_owned).to_vec());

    vec![
        kind(
            "issue",
            vec![
                key("aside", false, Form::Text),
                key("id", true, Form::Id),
                key("level", true, levels),
                key("text", true, Form::Text),
                key("where", true, Form::Text),
            ],
        ),
        kind("note", vec![key("text", true, Form::Text)]),
        kind(
            "reply",
            vec![
                key("issue", false, Form::Ref("issue".to_owned())),
                key("issues", false, Form::Refs("issue".to_owned())),
                key("text", true, Form::Text),
            ],
        ),
    ]
}

/// The entry `n` of a journal: a report that ended so, with `points`.
pub(crate) fn entry(n: i64, outcome: Outcome, points: Vec<Point>) -> Entry {
    Entry {
        n,
        from: "someone".to_owned(),
        at: None,
        what: What::Report {
            report: Report {
                task: "a task".to_owned(),
                outcome,
                head: String::new(),
                summary: String::new(),
                points,
            },
            answers: None,
        },
    }
}

/// Reports of the made-up kinds: two issues, one mended by a reply and one with a long aside, and no note.
pub(crate) fn reports() -> Vec<Entry> {
    let text = |said: &str| Said::Text(said.to_owned());
    let long = "A long aside. ".repeat(30);
    let issue = |id: &str, level: &str, said: &str| {
        Point::new(
            "issue",
            [
                ("id", text(id)),
                ("level", text(level)),
                ("text", text(said)),
                ("where", text("src/a.rs:12")),
            ],
        )
    };
    let mut aside = issue("I2", "small", "A label is cut.");

    aside.keys.insert("aside".to_owned(), text(&long));

    vec![
        entry(
            1,
            Outcome::Done,
            vec![issue("I1", "big", "A press is lost."), aside],
        ),
        entry(
            2,
            Outcome::Done,
            vec![Point::new(
                "reply",
                [("issue", text("I1")), ("text", text("Mended."))],
            )],
        ),
    ]
}

/// The run `flow-3`, open, as flow shows it while it does `status`, with `points` in its last report.
pub(crate) fn shown(status: Status, points: Vec<Point>) -> RunDetail {
    RunDetail {
        run: run("flow-3", "#3", status),
        last_report: Some(Report {
            task: "write".to_owned(),
            outcome: Outcome::NeedsDecision,
            head: "3e03".to_owned(),
            summary: "It asks.".to_owned(),
            points,
        }),
        worktree: None,
        folder: "runs/flow-3".to_owned(),
    }
}

/// A question that asks `text`, with its detail, and `options`.
pub(crate) fn question(text: &str, options: &[&str]) -> Point {
    let options = options.iter().map(|option| (*option).to_owned()).collect();

    Point::new(
        "question",
        [
            ("text", Said::from(text)),
            ("detail", Said::Text(format!("Why it asks: {text}"))),
            ("options", Said::Texts(options)),
        ],
    )
}

/// The entry `n` of a made-up journal that says `text`, at a minute of its own: the user's words when it is from
/// `maintainer`, else the report of the task `from`, done, whose summary is `text`.
pub(crate) fn says(n: i64, from: &str, text: &str) -> Entry {
    let mut entry = entry(n, Outcome::Done, Vec::new());

    entry.from = from.to_owned();
    entry.at = Some(format!("2026-12-23T10:{:02}:05Z", n % 60));

    match &mut entry.what {
        What::Report { report, .. } if from != "maintainer" => {
            report.task = from.to_owned();
            report.summary = text.to_owned();
        }
        what => {
            *what = What::Message {
                to: "write".to_owned(),
                words: text.to_owned(),
            }
        }
    }

    entry
}

/// What the store is given, as the stream would give it: by default, no run, no place, and a stream not answered.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SceneProps {
    /// The theme that the UI is drawn in: flow's by default.
    pub(crate) theme: Theme,
    pub(crate) runs: Vec<Run>,
    pub(crate) parallel: Option<Parallel>,
    pub(crate) feed: Feed,
    /// The run open, as flow shows it: it joins the runs.
    pub(crate) detail: Option<RunDetail>,
    /// The entries of its journal read, in order.
    pub(crate) story: Option<Vec<Entry>>,
    /// The runs that the button `Change the runs` gives the store, as the stream would, one after the other at each
    /// press, and the run open among them as flow would show it again: no button without them. The test thread cannot
    /// reach the engine's signals, so a press is its way in.
    pub(crate) then: Vec<Vec<Run>>,
    /// The workflows of the runs, as flow gives them.
    pub(crate) workflows: Vec<WorkflowDetail>,
    /// A workflow whose map is drawn alone in place of the shell, with no run.
    pub(crate) alone: Option<WorkflowDetail>,
    /// Changes of a branch, as its reads give them: the panel of the changes is drawn alone on the first ones, in place
    /// of the shell, and a button `Read again` gives the next ones at each press.
    pub(crate) changes: Vec<Changes>,
    /// Kinds of points, and the entries of a journal, as its reads give them: the panel of the findings is drawn alone
    /// on the first ones, in place of the shell, and a button `Read again` gives the next ones at each press.
    pub(crate) points: (Vec<WorkflowPoint>, Vec<Vec<Entry>>),
    /// Whether the button `Register the fonts` is there, which registers the fonts of the UI as the app does at its
    /// start: until it is pressed, the text is in the platform's font.
    pub(crate) fonts: bool,
    /// Whether the button `Change the colours` is there, which writes nsh's tokens with another colour, and the same
    /// fonts.
    pub(crate) colours: bool,
    /// What flow lists of its workflows, for the page of the workflows and the start of a run. Given, or with a
    /// `branch`, the client calls a made-up flow that serves them alone, by the routes of `Workflows`; else `address`.
    pub(crate) listed: Option<Vec<WorkflowSummary>>,
    /// What the made-up flow gives of the changes of any run, one for each call, in order, then the last one again.
    pub(crate) branch: Vec<Changes>,
    /// The calls that the client makes of the made-up flow.
    pub(crate) calls: Calls,
    /// The address of the flow that the client calls when there is no made-up one: by default one where nothing
    /// answers, so that a call fails as when flow cannot be reached.
    pub(crate) address: Option<String>,
    /// A made-up flow whose stream the scene follows, as the app does, in place of the others: the store is given the
    /// rest of these props, and then what that flow answers.
    pub(crate) follows: Option<Places>,
    /// Whether the made-up flow refuses each call that lists them, in order: past the last, it lists them.
    pub(crate) refuses: Vec<bool>,
    /// Whether a button `Change the stream` cuts the stream, and gives it back, at each press. It never takes the
    /// focus, as a cut does not.
    pub(crate) cuts: bool,
    /// Whether these two buttons change it [`LATE`] after the press: a dialog, once open, covers them.
    pub(crate) late: bool,
}

/// How long after the press a change comes, in a scene that is `late`: longer than a test takes, which moves its clock.
pub(crate) const LATE: Duration = Duration::from_secs(600);

/// Makes `change` now, or [`LATE`] from now.
fn change(late: bool, change: impl FnOnce() + 'static) {
    if late {
        spawn(async move {
            timer(LATE).await;
            change();
        });
    } else {
        change();
    }
}

/// The calls of a client, each by the name of its route, such as `runs_changes`, as it leaves the UI: a call is there
/// once the step of the test that makes it has ended, and a test reads them from its own thread.
#[derive(Debug, Clone, Default)]
pub(crate) struct Calls(Arc<Mutex<Vec<&'static str>>>);

impl Calls {
    /// How many calls of `route` were made.
    pub(crate) fn of(&self, route: &str) -> usize {
        let calls = self.0.lock().expect("no panic with the calls");

        calls.iter().filter(|call| **call == route).count()
    }
}

/// The same calls, not as many: the props of a scene are compared.
impl PartialEq for Calls {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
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
/// workflows listed and of the changes of a branch, where any other route is not found, else the address given.
pub(crate) struct Scene;

impl Component for Scene {
    type Props = SceneProps;
    type Event = NoEvent;

    fn view(props: SceneProps, _: Scope<NoEvent>) -> impl IntoElement {
        let address = props.address;

        look::dress(props.theme);

        let followed = props.follows.map(|flow| flow.client());

        provide_context(Caller::here(if let Some(api) = &followed {
            api.clone()
        } else if props.listed.is_some() || !props.branch.is_empty() {
            made_up(
                props.listed.unwrap_or_default(),
                props.refuses,
                props.branch,
                props.calls,
            )
        } else {
            client::builder()
                .build::<Api>(address.as_deref().unwrap_or("http://127.0.0.1:9"))
                .expect("an address")
        }));

        match followed {
            Some(api) => live::follow(api),
            None => provide_context(Reader::idle()),
        }

        let content = if let Some(workflow) = props.alone {
            map(&workflow, || None, Viewed::new()).into_element()
        } else if !props.changes.is_empty() {
            let pressed = pages::Pressed::new();

            read_again(props.changes, move |changes| {
                pages::changes(changes, pressed).into_element()
            })
        } else if !props.points.1.is_empty() {
            let (kinds, read) = props.points;
            let told = read.iter().map(|entries| fold(&kinds, entries)).collect();

            let opened = Opened::new();

            read_again(told, move |told| {
                pages::findings(told, opened).into_element()
            })
        } else {
            store::set_runs(props.runs);

            if let Some(detail) = props.detail.clone() {
                store::set_run(&detail.run.name, Some(detail.run.clone()));
                store::open(detail.run.name.clone());
                store::set_detail(detail);
            }

            if let (Some(run), Some(story)) = (untracked(store::open_run), props.story) {
                store::keep_story(&run.name, story);
            }

            for workflow in props.workflows {
                store::set_workflow(workflow);
            }

            if let Some(parallel) = props.parallel {
                store::set_parallel(parallel);
            }

            store::set_feed(props.feed);
            shell(At::first()).into_element()
        };
        // How many changes were given.
        let given = signal(0);
        let (then, shown, late) = (props.then, props.detail, props.late);
        let changes = (!then.is_empty()).then(|| {
            button()
                .accessibility_label("Change the runs")
                .on_press(move |_: &()| {
                    let next = given.get_untracked();

                    if let Some(runs) = then.get(next).cloned() {
                        let shown = shown.clone();

                        change(late, move || change_runs(&runs, shown.as_ref()));
                        given.set(next + 1);
                    }
                })
                .child(text("Change the runs"))
        });
        let cuts = props.cuts.then(|| {
            button()
                .accessibility_label("Change the stream")
                .focusable(false)
                .on_press(move |_: &()| {
                    change(late, || {
                        store::set_feed(match untracked(store::feed) {
                            Feed::Live => Feed::Lost("the test cut it".to_owned()),
                            _ => Feed::Live,
                        });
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

        let colours = props.colours.then(|| {
            button()
                .accessibility_label("Change the colours")
                .on_press(|_: &()| {
                    let mut drawn = Tokens::clone(&untracked(tokens));

                    drawn.set_color("brand", colour(|theme| theme.attention));
                    set_tokens(drawn);
                })
                .child(text("Change the colours"))
        });

        view()
            .flex_1()
            .child(content)
            .children(changes)
            .children(cuts)
            .children(register)
            .children(colours)
            .into_element()
    }
}

/// What `drawn` makes of the first of `values`, in a scroll view as the column of the open run, above a button `Read
/// again`, which gives the next one at each press, as another read of flow would, and a button `Draw again`, which
/// draws it anew, as the dock does where the user moves the panel.
fn read_again<T: Clone + PartialEq + 'static>(
    values: Vec<T>,
    drawn: impl Fn(Memo<T>) -> AnyElement + 'static,
) -> AnyElement {
    let (at, times) = (signal(0), signal(0));
    let last = values.len() - 1;
    let value = computed(move || values[at.get()].clone());

    view()
        .flex_1()
        .child(scroll().test_id("open").flex_1().child(dynamic(move || {
            times.get();
            untracked(|| drawn(value))
        })))
        .child(
            button()
                .accessibility_label("Read again")
                .on_press(move |_: &()| at.update(|at| *at = last.min(*at + 1)))
                .child(text("Read again")),
        )
        .child(
            button()
                .accessibility_label("Draw again")
                .on_press(move |_: &()| times.update(|times| *times += 1))
                .child(text("Draw again")),
        )
        .into_element()
}

/// Gives the store `then` as the stream would: the runs, and the run open among them as flow would show it again, as
/// `shown` when it was open before another one.
fn change_runs(then: &[Run], shown: Option<&RunDetail>) {
    store::set_runs(then.to_vec());

    // The stream reads the run open again at each change of it.
    let Some(mut detail) = store::open_detail().or_else(|| shown.cloned()) else {
        return;
    };
    let Some(run) = then.iter().find(|run| run.name == detail.run.name) else {
        return;
    };

    detail.run = run.clone();
    store::set_detail(detail);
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

/// The client of a made-up flow, which keeps its `calls`. It lists `workflows`, unless `refuses` says it refuses the
/// call, by the routes of `Page`, and gives the changes of any run, those of `branch`: that route alone of `Runs`, as
/// its trait wants them all. It is served in the process with no port: the client keeps it.
fn made_up(
    workflows: Vec<WorkflowSummary>,
    refuses: Vec<bool>,
    branch: Vec<Changes>,
    calls: Calls,
) -> ApiClient {
    let branch = Arc::new(Mutex::new(VecDeque::from(branch)));
    let changes = move || {
        let mut branch = branch.lock().expect("no panic with the changes");
        let next = match branch.len() {
            0 | 1 => branch.front().cloned(),
            _ => branch.pop_front(),
        };

        std::future::ready(next.map(Json).ok_or(StatusCode::NOT_FOUND))
    };
    let router = Page::router(PageServices {
        workflows: Listed {
            workflows,
            refuses: Arc::new(Mutex::new(refuses.into())),
        },
    })
    .route("/api/runs/{run}/changes", get(changes));
    let served = server::builder()
        .in_process(router)
        .expect("a runtime for the made-up flow");

    client::builder()
        .with(client::on_request(move |_, route| {
            let mut calls = calls.0.lock().expect("no panic with the calls");

            calls.push(route.operation_id());
        }))
        .build::<Api>(&served)
        .expect("a client of the made-up flow")
}

/// The engine's settings for the scene with `props`, in a window `width` wide and 960 high: 1440 has room for every
/// column, and 480 is one of a phone.
pub(crate) fn config(width: f32, props: SceneProps) -> EngineConfig {
    let root = windowed_root_with::<Scene>(move || props.clone());
    let mut config = EngineConfig::new(root);

    config.viewport = size(px(width), px(960.0));
    // A page, in a browser: the headless engine is a phone of iOS by default.
    config.environment.os = Os::Web;
    config.environment.idiom = Idiom::Desktop;
    config
}

/// The scene on a headless engine, in a window `width` wide, with `props`.
pub(crate) fn start(width: f32, props: SceneProps) -> Headless {
    Headless::start(config(width, props)).expect("the scene starts")
}
