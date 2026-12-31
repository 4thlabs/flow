use flow_api::{Colour, Theme};
use nsh_core::element::{AnyValue, NoEvent, PropError, PropSpec, Props, Slot, TsTypes};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, WAIT, windowed_root_with};

use super::*;

/// A made-up run of flow.
fn run(name: &str, subject: &str, status: Status) -> Run {
    Run {
        name: name.to_owned(),
        workflow: "review".to_owned(),
        repo: "4thlabs/flow".to_owned(),
        subject: subject.to_owned(),
        state: "write".to_owned(),
        status,
    }
}

/// A run of each group, mixed, and two that wait for the maintainer.
fn runs() -> Vec<Run> {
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

/// What the frame is given, as the stream would give it.
#[derive(Debug, Clone, PartialEq)]
struct SceneProps {
    runs: Vec<Run>,
    parallel: Option<Parallel>,
    feed: Feed,
}

/// Props that only the test sets, from Rust: no JS sees the scene.
impl Props for SceneProps {
    fn spec(_: &mut TsTypes) -> Vec<PropSpec> {
        Vec::new()
    }

    fn initial() -> Self {
        Self {
            runs: Vec::new(),
            parallel: None,
            feed: Feed::Connecting,
        }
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

/// The frame alone, drawn with the theme of flow, on what the test gives it.
struct Scene;

impl Component for Scene {
    type Props = SceneProps;
    type Event = NoEvent;

    fn view(props: SceneProps, _: Scope<NoEvent>) -> impl IntoElement {
        provide_context(Theme::default());

        let runs = signal(props.runs);
        let parallel = signal(props.parallel);
        let feed = signal(props.feed);

        frame(runs.read_only(), parallel.read_only(), feed.read_only())
    }
}

/// The frame on a headless engine, on `runs`, with `parallel` and `feed`.
fn start(runs: Vec<Run>, parallel: Option<Parallel>, feed: Feed) -> Headless {
    let props = SceneProps {
        runs,
        parallel,
        feed,
    };
    let root = windowed_root_with::<Scene>(move || props.clone());

    let mut config = EngineConfig::new(root);

    // The size of the mock-up: the runs and the open run side by side.
    config.viewport = size(px(1440.0), px(1080.0));

    Headless::start(config).expect("the frame starts")
}

/// The texts on the screen that are one of `among`, in the order they show.
fn shown<'a>(app: &Headless, among: &[&'a str]) -> Vec<&'a str> {
    let texts = app.screen().texts();

    texts
        .iter()
        .filter_map(|text| among.iter().find(|among| *among == text).copied())
        .collect()
}

#[test]
fn a_run_is_in_the_group_of_its_status() {
    let groups: Vec<_> = runs().iter().map(|run| Group::of(&run.status)).collect();

    assert_eq!(
        groups,
        [
            Group::Arrived,
            Group::UnderWay,
            Group::Waits,
            Group::UnderWay,
            Group::Waits,
            Group::Arrived,
        ]
    );
}

#[test]
fn the_groups_keep_their_order_and_the_order_of_their_runs() {
    let names = |runs: &[Run]| runs.iter().map(|run| run.name.clone()).collect::<Vec<_>>();
    let groups: Vec<_> = grouped(&runs(), "")
        .into_iter()
        .map(|(group, runs)| (group, names(&runs)))
        .collect();

    assert_eq!(
        groups,
        [
            (Group::Waits, vec!["flow-3".to_owned(), "flow-5".to_owned()]),
            (
                Group::UnderWay,
                vec!["flow-2".to_owned(), "flow-4".to_owned()]
            ),
            (
                Group::Arrived,
                vec!["flow-1".to_owned(), "api-6".to_owned()]
            ),
        ]
    );
}

#[test]
fn the_search_finds_a_run_by_its_name_subject_repo_or_workflow() {
    let login = run("api-6", "fix-login", Status::Stopped);

    for search in ["", "API-6", "Login", "4THLABS/", "review", " login "] {
        assert!(finds(search, &login), "{search:?}");
    }

    assert!(!finds("flow-1", &login));
    assert_eq!(grouped(&runs(), "nothing"), []);
}

#[test]
fn a_card_says_what_its_run_does() {
    let said: Vec<_> = runs().iter().map(doing).collect();

    assert_eq!(
        said,
        [
            "Ended",
            "write, at work",
            "Asks you a question",
            "In the queue",
            "Paused: a limit of the API",
            "Stopped",
        ]
    );
}

#[test]
fn the_runs_show_in_their_three_groups() -> Result<(), String> {
    let mut app = start(runs(), None, Feed::Live);

    app.wait_for("text:Waits for you")?;

    let order = [
        "Waits for you",
        "flow-3",
        "flow-5",
        "Under way",
        "flow-2",
        "flow-4",
        "Arrived",
        "flow-1",
        "api-6",
    ];

    assert_eq!(shown(&app, &order), order);
    app.wait_for("label:flow-3, Asks you a question")?;
    app.wait_for("label:flow-5, Paused: a limit of the API")
}

#[test]
fn an_empty_group_is_not_shown() -> Result<(), String> {
    let mut app = start(vec![run("flow-2", "#2", Status::Working)], None, Feed::Live);

    app.wait_for("text:Under way")?;

    assert!(!app.shows("Waits for you"));
    assert!(!app.shows("Arrived"));
    Ok(())
}

#[test]
fn the_search_filters_the_runs() -> Result<(), String> {
    let mut app = start(runs(), None, Feed::Live);

    app.wait_for("text:flow-1")?;
    app.type_text("label:Find a run", "LOGIN")?;
    app.wait_for_gone("text:flow-1", WAIT)?;

    assert!(app.shows("api-6"));
    assert!(!app.shows("Waits for you"));
    Ok(())
}

#[test]
fn a_press_opens_a_run() -> Result<(), String> {
    let mut app = start(runs(), None, Feed::Live);

    app.wait_for("text:Open a run to see it here.")?;
    app.press("label:api-6, Stopped")?;
    app.wait_for("text:fix-login")?;
    app.wait_for("text:4thlabs/flow, workflow review. write, stopped")?;

    assert!(!app.shows("Open a run to see it here."));
    assert!(app.screen().selected("label:api-6, Stopped")?);
    Ok(())
}

#[test]
fn a_run_that_waits_has_an_edge_in_attention_and_the_open_one_in_text() -> Result<(), String> {
    let theme = Theme::default();
    let mut app = start(runs(), None, Feed::Live);

    app.wait_for("label:api-6, Stopped")?;
    app.press("label:api-6, Stopped")?;
    app.wait_for("text:fix-login")?;

    let looks = |label: &str| {
        let style = app.screen().view_style(&format!("label:{label}"))?;
        let style = style.ok_or_else(|| format!("no card {label}"))?;

        Ok::<_, String>((style.background_color, style.border_colors[0]))
    };

    assert_eq!(
        looks("flow-3, Asks you a question")?,
        (Some(packed(theme.panel)), packed(theme.attention))
    );
    assert_eq!(
        looks("flow-5, Paused: a limit of the API")?,
        (Some(packed(theme.panel)), packed(theme.attention))
    );
    assert_eq!(
        looks("flow-2, write, at work")?,
        (Some(packed(theme.panel)), packed(theme.panel))
    );
    assert_eq!(
        looks("api-6, Stopped")?,
        (Some(packed(theme.selected)), packed(theme.text))
    );
    Ok(())
}

/// A colour as the screen gives it, `0xRRGGBBAA`.
fn packed(colour: Colour) -> u32 {
    let [red, green, blue] = colour.rgb();

    u32::from_be_bytes([red, green, blue, u8::MAX])
}

#[test]
fn a_lost_stream_says_so_and_keeps_the_runs_open() -> Result<(), String> {
    let lost = Feed::Lost("the server does not answer".to_owned());
    let mut app = start(runs(), None, lost);

    app.wait_for("text:Not live, trying again: the server does not answer")?;
    app.press("label:flow-3, Asks you a question")?;
    app.wait_for("text:4thlabs/flow, workflow review. write, waiting for an answer")
}

#[test]
fn a_stream_not_answered_yet_says_so() -> Result<(), String> {
    let mut app = start(Vec::new(), None, Feed::Connecting);

    app.wait_for("text:Connecting to flow…")?;

    assert!(!app.shows("No run yet."));
    Ok(())
}

#[test]
fn no_run_yet_says_so() -> Result<(), String> {
    let mut app = start(Vec::new(), None, Feed::Live);

    app.wait_for("text:No run yet.")?;

    assert!(!app.shows("Connecting to flow…"));
    Ok(())
}

#[test]
fn the_places_taken_are_those_of_the_runs_at_work_and_paused() -> Result<(), String> {
    let parallel = Parallel {
        count: 3,
        default: 3,
    };
    let mut app = start(runs(), Some(parallel), Feed::Live);

    app.wait_for("text:2 of 3 places taken")
}

#[test]
fn no_place_shows_until_flow_says_them() -> Result<(), String> {
    let mut app = start(runs(), None, Feed::Live);

    app.wait_for("text:flow-1")?;

    assert!(!app.shows("places taken"));
    Ok(())
}

#[test]
fn on_a_narrow_screen_the_runs_come_first() -> Result<(), String> {
    let mut app = start(runs(), None, Feed::Live);

    app.wait_for("text:flow-1")?;

    let side_by_side = layouts(&app)?;

    app.set_viewport(size(px(600.0), px(900.0)))?;
    app.wait_for("text:flow-1")?;

    let one_above_the_other = layouts(&app)?;

    assert!(side_by_side.0.origin.x < side_by_side.1.origin.x);
    assert_eq!(side_by_side.0.origin.y, side_by_side.1.origin.y);
    assert!(one_above_the_other.0.origin.y < one_above_the_other.1.origin.y);
    assert_eq!(
        one_above_the_other.0.origin.x,
        one_above_the_other.1.origin.x
    );
    Ok(())
}

#[test]
fn the_column_of_the_runs_reaches_the_bottom_of_the_window() -> Result<(), String> {
    let mut app = start(vec![run("flow-2", "#2", Status::Working)], None, Feed::Live);

    app.wait_for("text:flow-2")?;

    let (runs, _) = layouts(&app)?;

    assert_eq!(runs.bottom(), px(1080.0), "{runs:?}");
    Ok(())
}

/// Where the runs and the open run are.
fn layouts(app: &Headless) -> Result<(Bounds<Points>, Bounds<Points>), String> {
    let bounds = |selector: &str| {
        let layout = app.screen().layout(selector)?;

        layout
            .map(|layout| layout.bounds)
            .ok_or_else(|| format!("no {selector}"))
    };

    Ok((bounds("id:runs")?, bounds("id:open")?))
}
