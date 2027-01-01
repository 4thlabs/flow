//! The shell on made-up runs, on nsh's headless engine.

use flow_api::{Parallel, Status, Theme};
use nsh_core::prelude::*;
use nsh_testing::{Headless, WAIT};

use crate::scene::{SceneProps, packed, run, runs, start};
use crate::store::Feed;

/// The texts on the screen that are one of `among`, in the order they show.
fn shown<'a>(app: &Headless, among: &[&'a str]) -> Vec<&'a str> {
    let texts = app.screen().texts();

    texts
        .iter()
        .filter_map(|text| among.iter().find(|among| *among == text).copied())
        .collect()
}

#[test]
fn the_runs_show_in_their_three_groups() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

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
    let mut app = start(
        WIDE,
        SceneProps {
            runs: vec![run("flow-2", "#2", Status::Working)],
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Under way")?;

    assert!(!app.shows("Waits for you"));
    assert!(!app.shows("Arrived"));
    Ok(())
}

#[test]
fn the_search_filters_the_runs() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:flow-1")?;
    app.type_text("label:Find a run", "LOGIN")?;
    app.wait_for_gone("text:flow-1", WAIT)?;

    assert!(app.shows("api-6"));
    assert!(!app.shows("Waits for you"));
    Ok(())
}

#[test]
fn a_press_opens_a_run() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Open a run to see it here.")?;
    app.press("label:api-6, Stopped")?;
    app.wait_for("text:fix-login")?;
    app.wait_for("text:4thlabs/flow, workflow review. write, stopped")?;

    assert!(!app.shows("Open a run to see it here."));
    assert!(app.screen().selected("label:api-6, Stopped")?);
    Ok(())
}

#[test]
fn a_run_that_leaves_the_list_closes() -> Result<(), String> {
    let then = runs()
        .into_iter()
        .filter(|run| run.name != "api-6")
        .collect();
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            then: Some(then),
            ..SceneProps::default()
        },
    );

    app.wait_for("label:api-6, Stopped")?;
    app.press("label:api-6, Stopped")?;
    app.wait_for("text:fix-login")?;
    app.press("label:Change the runs")?;
    app.wait_for("text:Open a run to see it here.")?;

    assert!(!app.shows("fix-login"));
    Ok(())
}

#[test]
fn a_run_that_waits_has_an_edge_in_attention_and_the_open_one_in_text() -> Result<(), String> {
    let theme = Theme::default();
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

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

#[test]
fn a_lost_stream_says_so_and_keeps_the_runs_open() -> Result<(), String> {
    let lost = Feed::Lost("the server does not answer".to_owned());
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: lost,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Not live, trying again: the server does not answer")?;
    app.press("label:flow-3, Asks you a question")?;
    app.wait_for("text:4thlabs/flow, workflow review. write, waiting for an answer")
}

#[test]
fn a_stream_not_answered_yet_says_so() -> Result<(), String> {
    let mut app = start(WIDE, SceneProps::default());

    app.wait_for("text:Connecting to flow…")?;

    assert!(!app.shows("No run yet."));
    Ok(())
}

#[test]
fn no_run_yet_says_so() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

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
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            parallel: Some(parallel),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:2 of 3 places taken")
}

#[test]
fn no_place_shows_until_flow_says_them() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:flow-1")?;

    assert!(!app.shows("places taken"));
    Ok(())
}

/// The width of the mock-up, and one of a phone: compact, as it is below 600 points.
const WIDE: f32 = 1440.0;
const NARROW: f32 = 480.0;

/// What the open run `flow-3` says of itself.
const ASKING: &str = "4thlabs/flow, workflow review. write, waiting for an answer";

/// Which of the three columns show: the side bar, the runs and the open run.
fn columns(app: &Headless) -> [bool; 3] {
    ["flow", "Waits for you", "Open a run to see it here."].map(|text| app.shows(text))
}

#[test]
fn a_wide_window_shows_the_side_bar_the_runs_and_the_open_run() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Waits for you")?;

    assert_eq!(columns(&app), [true, true, true]);
    assert!(!app.shows("Menu"));
    app.press("label:flow-3, Asks you a question")?;
    app.wait_for(&format!("text:{ASKING}"))?;

    assert!(app.shows("Waits for you"));
    assert!(!app.shows("Runs"));
    Ok(())
}

#[test]
fn a_narrow_window_shows_one_column_at_a_time() -> Result<(), String> {
    let mut app = start(
        NARROW,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Waits for you")?;

    assert_eq!(columns(&app), [false, true, false]);
    app.press("label:flow-3, Asks you a question")?;
    app.wait_for(&format!("text:{ASKING}"))?;

    assert!(!app.shows("Waits for you"));
    assert!(!app.shows("flow"));
    app.press("text:Runs")?;
    app.wait_for("text:Waits for you")?;

    assert!(!app.shows(ASKING));
    app.press("text:Menu")?;
    app.wait_for("text:flow")?;

    assert_eq!(columns(&app), [true, false, false]);
    Ok(())
}

#[test]
fn each_column_reaches_the_bottom_of_the_window() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: vec![run("flow-2", "#2", Status::Working)],
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:flow-2")?;

    for column in ["id:side", "id:runs", "id:open"] {
        let layout = app.screen().layout(column)?;
        let bounds = layout.ok_or_else(|| format!("no {column}"))?.bounds;

        assert_eq!(bounds.bottom(), px(960.0), "{column} {bounds:?}");
    }

    Ok(())
}
