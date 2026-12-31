//! The shell on made-up runs, on nsh's headless engine.

use flow_api::{Colour, Parallel, Status, Theme};
use nsh_core::prelude::*;
use nsh_testing::{Headless, WAIT};

use crate::scene::{SceneProps, run, runs, start};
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
    let mut app = start(SceneProps {
        runs: runs(),
        feed: Feed::Live,
        ..SceneProps::default()
    });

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
    let mut app = start(SceneProps {
        runs: vec![run("flow-2", "#2", Status::Working)],
        feed: Feed::Live,
        ..SceneProps::default()
    });

    app.wait_for("text:Under way")?;

    assert!(!app.shows("Waits for you"));
    assert!(!app.shows("Arrived"));
    Ok(())
}

#[test]
fn the_search_filters_the_runs() -> Result<(), String> {
    let mut app = start(SceneProps {
        runs: runs(),
        feed: Feed::Live,
        ..SceneProps::default()
    });

    app.wait_for("text:flow-1")?;
    app.type_text("label:Find a run", "LOGIN")?;
    app.wait_for_gone("text:flow-1", WAIT)?;

    assert!(app.shows("api-6"));
    assert!(!app.shows("Waits for you"));
    Ok(())
}

#[test]
fn a_press_opens_a_run() -> Result<(), String> {
    let mut app = start(SceneProps {
        runs: runs(),
        feed: Feed::Live,
        ..SceneProps::default()
    });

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
    let mut app = start(SceneProps {
        runs: runs(),
        feed: Feed::Live,
        then: Some(then),
        ..SceneProps::default()
    });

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
    let mut app = start(SceneProps {
        runs: runs(),
        feed: Feed::Live,
        ..SceneProps::default()
    });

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
    let mut app = start(SceneProps {
        runs: runs(),
        feed: lost,
        ..SceneProps::default()
    });

    app.wait_for("text:Not live, trying again: the server does not answer")?;
    app.press("label:flow-3, Asks you a question")?;
    app.wait_for("text:4thlabs/flow, workflow review. write, waiting for an answer")
}

#[test]
fn a_stream_not_answered_yet_says_so() -> Result<(), String> {
    let mut app = start(SceneProps::default());

    app.wait_for("text:Connecting to flow…")?;

    assert!(!app.shows("No run yet."));
    Ok(())
}

#[test]
fn no_run_yet_says_so() -> Result<(), String> {
    let mut app = start(SceneProps {
        feed: Feed::Live,
        ..SceneProps::default()
    });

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
    let mut app = start(SceneProps {
        runs: runs(),
        parallel: Some(parallel),
        feed: Feed::Live,
        ..SceneProps::default()
    });

    app.wait_for("text:2 of 3 places taken")
}

#[test]
fn no_place_shows_until_flow_says_them() -> Result<(), String> {
    let mut app = start(SceneProps {
        runs: runs(),
        feed: Feed::Live,
        ..SceneProps::default()
    });

    app.wait_for("text:flow-1")?;

    assert!(!app.shows("places taken"));
    Ok(())
}

#[test]
fn on_a_narrow_screen_the_runs_come_first() -> Result<(), String> {
    let mut app = start(SceneProps {
        runs: runs(),
        feed: Feed::Live,
        ..SceneProps::default()
    });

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
    let mut app = start(SceneProps {
        runs: vec![run("flow-2", "#2", Status::Working)],
        feed: Feed::Live,
        ..SceneProps::default()
    });

    app.wait_for("text:flow-2")?;

    let (runs, _) = layouts(&app)?;

    assert_eq!(runs.bottom(), px(1080.0), "{runs:?}");
    Ok(())
}

#[test]
fn on_a_narrow_screen_the_open_run_comes_just_below_the_runs() -> Result<(), String> {
    let few = vec![
        run("flow-2", "#2", Status::Working),
        run("flow-3", "#3", Status::Asking),
    ];
    let mut app = start(SceneProps {
        runs: few,
        feed: Feed::Live,
        ..SceneProps::default()
    });

    app.set_viewport(size(px(480.0), px(900.0)))?;
    app.wait_for("text:flow-2")?;

    let (runs, open) = layouts(&app)?;
    let last = app.screen().layout("label:flow-2, write, at work")?;
    let last = last.ok_or("no card flow-2")?.bounds;

    // The list ends below its last card by its own padding, 28 points, and the open run begins there.
    assert_eq!(runs.bottom(), last.bottom() + px(28.0), "{runs:?} {last:?}");
    assert_eq!(open.origin.y, runs.bottom(), "{runs:?} {open:?}");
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
