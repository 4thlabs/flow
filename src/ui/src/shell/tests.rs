//! The shell on made-up runs, on nsh's headless engine.

mod bars;

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use flow_api::{Colour, FileChange, Parallel, Run, RunDetail, Status, Theme, WorkflowSummary};
use nsh_core::platform::Lifecycle;
use nsh_core::prelude::*;
use nsh_core::time::Clock;
use nsh_testing::{DragOptions, Headless, MemoryStorage, WAIT};

use crate::look;
use crate::scene::{
    Calls, SceneProps, adding, changes, config, file, packed, question, run, runs,
    shown as detail_of, start,
};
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
    app.wait_for("text:4thlabs/api fix-login, workflow review")?;

    assert!(!app.shows("Open a run to see it here."));
    assert!(app.screen().selected("label:api-6, Stopped")?);

    // Its tabs, the first one open.
    app.wait_for("text:Changes")?;
    assert!(app.screen().selected("role:tab[Story]")?);
    Ok(())
}

#[test]
fn the_heading_of_the_open_run_says_where_it_is_what_it_is_called_and_what_it_does()
-> Result<(), String> {
    let theme = Theme::default();
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );
    let opened = [
        (
            "flow-3, Asks you a question",
            "Asks you a question, for ",
            theme.attention,
        ),
        (
            "flow-2, write, at work",
            "write, at work, for ",
            theme.working,
        ),
        ("flow-4, In the queue", "In the queue, for ", theme.quiet),
        ("api-6, Stopped", "Stopped, for ", theme.quiet),
    ];

    for (row, doing, ink) in opened {
        app.wait_for(&format!("label:{row}"))?;
        app.press(&format!("label:{row}"))?;

        // What it does and for how long, which the clock moves.
        app.wait_until("what the open run does", WAIT, |screen| {
            screen.texts().iter().any(|text| text.starts_with(doing))
        })?;

        let screen = app.screen();
        let now = screen
            .texts()
            .into_iter()
            .find(|text| text.starts_with(doing))
            .ok_or("what the open run does")?;

        assert_eq!(
            app.screen().span_style(&format!("text:{now}"))?.color.0,
            packed(ink),
            "{now}"
        );
    }

    let heading = app.screen().match_texts("id:open")?;

    assert!(
        heading
            .concat()
            .starts_with("4thlabs/api fix-login, workflow reviewfix-loginStopped, for "),
        "{heading:?}"
    );
    assert_eq!(
        app.screen()
            .span_style("text:4thlabs/api fix-login, workflow review")?
            .color
            .0,
        packed(theme.quiet)
    );
    assert!(!app.shows("4thlabs/api, workflow review. write, stopped"));

    app.press("label:flow-2, write, at work")?;
    app.wait_for("text:4thlabs/flow #2, workflow review")?;
    app.wait_for("text:The runs as light rows")?;
    Ok(())
}

/// What acts on the run is at the right of the first line, whatever this line says, and the title has the whole width
/// below it: on a phone, on a window of two narrow columns and on a wide one.
#[test]
fn the_heading_of_the_open_run_has_the_width_of_its_column() -> Result<(), String> {
    let title =
        "A title long enough to take the whole width of its column, and more than a line of it";
    let repo = "an-organisation/a-repository-with-quite-a-long-name-of-its-own";

    for width in [320.0, 390.0, 600.0, 700.0, WIDE] {
        let detail = detail_of(Status::Working, Vec::new());
        let run = Run {
            title: Some(title.to_owned()),
            repo: repo.to_owned(),
            ..detail.run.clone()
        };
        let mut app = start(
            width,
            SceneProps {
                detail: Some(RunDetail { run, ..detail }),
                feed: Feed::Live,
                ..SceneProps::default()
            },
        );

        if width < 600.0 {
            app.wait_for("label:flow-3, write, at work")?;
            app.press("label:flow-3, write, at work")?;
        }

        app.wait_for("role:button[Stop]")?;

        let at = |part: &str| -> Result<Bounds<Points>, String> {
            Ok(app.screen().layout(part)?.ok_or(part)?.bounds)
        };
        let column = at("id:open")?;
        let (start, end) = (
            column.left() + px(look::MARGIN),
            column.right() - px(look::MARGIN),
        );
        let (place, stop) = (
            at(&format!("text:{repo} #3, workflow review"))?,
            at("role:button[Stop]")?,
        );
        let (named, panels) = (
            at(&format!("id:open >> text:{title}"))?,
            at("role:button[Panels]")?,
        );

        assert_eq!(stop.right(), end, "{width}");
        assert_eq!(panels.top(), stop.top(), "{width}");
        assert!(place.left() == start && place.right() <= end, "{width}");
        assert_eq!(
            (named.left(), named.size.width),
            (start, end - start),
            "{width}"
        );
        assert!(named.top() >= place.bottom().max(stop.bottom()), "{width}");

        // Alone, the place is below the way back: else it is beside the buttons, and never pushes them down.
        if width < 600.0 {
            assert!(place.top() >= stop.bottom(), "{width}: {place:?}");
        } else {
            assert!(place.right() <= panels.left(), "{width}: {place:?}");
            assert!(place.top() >= column.top() + px(10.0), "{width}");
            assert!(stop.top() <= column.top() + px(look::TOP), "{width}");
        }
    }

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
            then: vec![then],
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
fn a_row_is_on_no_ground_but_the_open_one_and_its_mark_says_its_status() -> Result<(), String> {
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
    app.wait_for("text:4thlabs/api fix-login, workflow review")?;

    let (ring, dot) = (
        |colour: Colour| (packed(colour), None),
        |colour: Colour| (packed(colour), Some(packed(colour))),
    );

    // The pointer is on it still, and changes nothing.
    app.hover("label:api-6, Stopped")?;

    let style = |selector: &str| {
        let style = app.screen().view_style(selector)?;

        style.ok_or_else(|| format!("no {selector}"))
    };
    let ground = |label: &str| Ok::<_, String>(style(&format!("label:{label}"))?.background_color);
    let mark = |label: &str| {
        let style = style(&format!("label:{label} >> id:mark"))?;

        Ok::<_, String>((style.border_colors[0], style.background_color))
    };

    assert_eq!(ground("api-6, Stopped")?, Some(packed(theme.selected)));
    assert_eq!(ground("flow-3, Asks you a question")?, None);
    assert_eq!(mark("flow-3, Asks you a question")?, ring(theme.attention));
    assert_eq!(
        mark("flow-5, Paused: a limit of the API")?,
        ring(theme.attention)
    );
    assert_eq!(mark("flow-2, write, at work")?, dot(theme.working));
    assert_eq!(mark("flow-4, In the queue")?, ring(theme.quiet));
    assert_eq!(mark("flow-1, Ended")?, ring(theme.quiet));
    assert_eq!(mark("api-6, Stopped")?, ring(theme.quiet));
    Ok(())
}

#[test]
fn a_row_says_what_its_run_is_called_and_its_heading_says_its_group() -> Result<(), String> {
    let theme = Theme::default();
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("label:flow-3, Asks you a question")?;

    // What it is called, its name, its age, which the clock moves, and what it does.
    let said = |label: &str| {
        let texts = app.screen().match_texts(&format!("label:{label}"))?;

        texts
            .into_iter()
            .next()
            .ok_or_else(|| format!("no {label}"))
    };
    let asking = said("flow-3, Asks you a question")?;
    let queued = said("flow-4, In the queue")?;

    assert!(
        asking.starts_with("The workflow as a metro mapflow-3"),
        "{asking}"
    );
    assert!(asking.ends_with("Asks you a question"), "{asking}");
    assert!(queued.starts_with("#4flow-4"), "{queued}");

    let ink = |selector: &str| app.screen().span_style(selector).map(|style| style.color.0);

    assert_eq!(ink("text:Waits for you")?, packed(theme.attention));
    assert_eq!(ink("text:Under way")?, packed(theme.quiet));
    assert_eq!(ink("text:Asks you a question")?, packed(theme.attention));
    assert_eq!(ink("text:In the queue")?, packed(theme.quiet));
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

    app.wait_for("text:Not live")?;
    app.wait_for("text:the server does not answer")?;
    app.press("label:flow-3, Asks you a question")?;
    app.wait_for("text:4thlabs/flow #3, workflow review")
}

#[test]
fn a_stream_not_answered_yet_says_so() -> Result<(), String> {
    let mut app = start(WIDE, SceneProps::default());

    app.wait_for("text:Connecting…")?;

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

    assert!(!app.shows("Connecting…"));
    assert!(app.shows("Live"));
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

    app.wait_for("label:2 of 3 places taken")?;
    app.wait_for("text:2 of 3")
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

    assert!(!app.shows("Places"));
    Ok(())
}

/// The width of a window with room for every column, and one of a phone: compact, as it is below 600 points.
const WIDE: f32 = 1440.0;
const NARROW: f32 = 480.0;

/// The button that goes back to the runs, and the entry of the runs in the menu.
const BACK: &str = "role:button[Runs]";
const RUNS: &str = "role:tab[Runs]";

/// The button that opens the start of a run.
const NEW: &str = "role:button[New run]";

/// What the open run `flow-3` says of itself.
const ASKING: &str = "4thlabs/flow #3, workflow review";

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
    assert_eq!(app.screen().count(BACK)?, 0);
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
    app.press(BACK)?;
    app.wait_for("text:Waits for you")?;

    assert!(!app.shows(ASKING));
    app.press("text:Menu")?;
    app.wait_for("text:flow")?;

    // The run stays open, in its column, which does not show.
    assert_eq!(columns(&app), [true, false, false]);
    assert!(!app.shows(ASKING));
    // The entry of the runs is open already: a press on it shows them all the same.
    assert!(app.screen().selected(RUNS)?);
    app.press(RUNS)?;
    app.wait_for("text:Waits for you")?;

    assert_eq!(columns(&app), [false, true, false]);
    Ok(())
}

#[test]
fn on_a_narrow_window_an_arrow_in_the_repositories_keeps_the_side_bar() -> Result<(), String> {
    let mut app = start(
        NARROW,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Menu")?;
    app.press("text:Menu")?;
    app.wait_for("role:radio[All]")?;
    // Tab goes to New run, to the menu, then to the repositories, at the one checked.
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("down")?;
    app.wait_until("api is checked", WAIT, |screen| {
        screen.selected("role:radio[api]") == Ok(true)
    })?;

    assert_eq!(columns(&app), [true, false, false]);
    Ok(())
}

#[test]
fn a_window_that_changes_width_keeps_the_run_open() -> Result<(), String> {
    let mut app = start(
        NARROW,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("label:flow-3, Asks you a question")?;
    app.press("label:flow-3, Asks you a question")?;
    app.wait_for(&format!("text:{ASKING}"))?;
    app.set_viewport(size(px(WIDE), px(960.0)))?;
    app.wait_for("text:Waits for you")?;

    assert!(app.shows("flow"));
    assert!(app.shows(ASKING));
    assert_eq!(app.screen().count(BACK)?, 0);
    app.set_viewport(size(px(NARROW), px(960.0)))?;
    app.wait_for_gone("text:Waits for you", WAIT)?;

    assert!(app.shows(ASKING));
    assert!(!app.shows("flow"));
    assert_eq!(app.screen().count(BACK)?, 1);
    Ok(())
}

#[test]
fn a_repository_that_no_run_has_any_more_is_chosen_no_more() -> Result<(), String> {
    let without: Vec<Run> = runs()
        .into_iter()
        .filter(|run| run.name != "api-6")
        .collect();
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            then: vec![without, runs()],
            ..SceneProps::default()
        },
    );

    app.wait_for("role:radio[api]")?;
    app.press("role:radio[api]")?;
    app.wait_for_gone("label:flow-1, Ended", WAIT)?;
    app.press("label:Change the runs")?;
    app.wait_for_gone("role:radio[api]", WAIT)?;
    app.wait_for("label:flow-1, Ended")?;
    // A run of it comes back: the list keeps every run.
    app.press("label:Change the runs")?;
    app.wait_for("role:radio[api]")?;

    assert!(app.screen().selected("role:radio[All]")?);
    assert!(app.shows("flow-1"));
    assert!(app.shows("api-6"));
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

#[test]
fn the_menu_opens_the_runs_and_counts_those_that_wait() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for(RUNS)?;

    assert!(app.screen().selected(RUNS)?);
    assert_eq!(app.screen().match_texts(RUNS)?, ["Runs2"]);
    // Whatever the repository, the badge counts every run that waits.
    app.press("role:radio[api]")?;
    app.wait_for_gone("text:flow-3", WAIT)?;

    assert_eq!(app.screen().match_texts(RUNS)?, ["Runs2"]);
    Ok(())
}

#[test]
fn no_badge_shows_while_no_run_waits() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: vec![run("flow-2", "#2", Status::Working)],
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:flow-2")?;

    assert_eq!(app.screen().match_texts(RUNS)?, ["Runs"]);
    Ok(())
}

#[test]
fn a_repository_keeps_its_runs_with_the_search() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("role:radio[All]")?;

    assert!(app.screen().selected("role:radio[All]")?);
    assert_eq!(
        app.screen().match_texts("role:radiogroup")?,
        ["All6api1flow5"]
    );
    app.press("role:radio[api]")?;
    app.wait_for_gone("text:flow-1", WAIT)?;

    assert!(app.shows("api-6"));
    assert!(app.screen().selected("role:radio[api]")?);
    app.press("role:radio[All]")?;
    app.wait_for("text:flow-1")?;
    app.type_text("label:Find a run", "flow-3")?;
    app.press("role:radio[flow]")?;
    app.wait_for_gone("text:flow-1", WAIT)?;

    assert!(app.shows("Asks you a question"));
    app.press("role:radio[api]")?;
    app.wait_for_gone("label:flow-3, Asks you a question", WAIT)?;

    assert!(!app.shows("api-6"));
    Ok(())
}

#[test]
fn two_repositories_of_the_same_last_name_show_by_their_whole_names() -> Result<(), String> {
    let mut runs = runs();

    runs.push(Run {
        repo: "other/flow".to_owned(),
        ..run("flow-7", "#7", Status::Queued)
    });

    let mut app = start(
        WIDE,
        SceneProps {
            runs,
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("role:radio[other/flow]")?;

    assert_eq!(
        app.screen().match_texts("role:radiogroup")?,
        ["All74thlabs/flow5api1other/flow1"]
    );
    app.press("role:radio[other/flow]")?;
    app.wait_for_gone("text:flow-1", WAIT)?;

    assert!(app.shows("flow-7"));
    Ok(())
}

#[test]
fn the_places_and_the_stream_are_at_the_bottom_of_the_side_bar() -> Result<(), String> {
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

    app.wait_for("text:Live")?;

    let top = |selector: &str| {
        let layout = app.screen().layout(selector)?;

        layout
            .map(|layout| layout.bounds.origin.y)
            .ok_or_else(|| format!("no {selector}"))
    };

    assert!(top("text:Repositories")? < top("text:Places")?);
    assert!(top("text:Places")? < top("text:Connection")?);
    assert!(top("text:Connection")? > px(880.0));
    Ok(())
}

/// Three made-up workflows: two with what they are for, and one that flow refuses.
fn listed() -> Vec<WorkflowSummary> {
    let workflow = |name: &str, description: Option<&str>, refused: Option<&str>| WorkflowSummary {
        name: name.to_owned(),
        description: description.map(str::to_owned),
        refused: refused.map(str::to_owned),
        figures: None,
    };

    vec![
        workflow("fast", Some("One review, for a small change."), None),
        workflow("team", Some("A lead splits the work."), None),
        workflow("broken", None, Some("workflow.toml: no state `end`")),
    ]
}

#[test]
fn the_menu_opens_the_workflows_in_the_place_of_the_runs_and_the_run_open() -> Result<(), String> {
    let theme = Theme::default();
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            listed: Some(listed()),
            ..SceneProps::default()
        },
    );

    app.wait_for("role:tab[Workflows]")?;
    app.press("role:tab[Workflows]")?;
    app.wait_for("text:One review, for a small change.")?;

    // The content column goes: no search, no runs, no run open.
    assert!(app.screen().selected("role:tab[Workflows]")?);
    assert!(!app.shows("Waits for you"));
    assert!(!app.shows("Open a run to see it here."));
    assert_eq!(
        shown(&app, &["Workflows", "fast", "team", "broken"]),
        ["Workflows", "Workflows", "fast", "team", "broken"]
    );
    assert_eq!(
        app.screen()
            .span_style("text:workflow.toml: no state `end`")?
            .color
            .0,
        packed(theme.attention)
    );
    assert_eq!(
        app.screen()
            .span_style("text:A lead splits the work.")?
            .color
            .0,
        packed(theme.quiet)
    );

    // And comes back with the runs.
    app.press(RUNS)?;
    app.wait_for("text:Waits for you")?;

    assert_eq!(columns(&app), [true, true, true]);
    Ok(())
}

#[test]
fn the_workflows_say_when_flow_did_not_list_them() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            feed: Feed::Live,
            listed: Some(listed()),
            refuses: vec![true],
            ..SceneProps::default()
        },
    );

    app.wait_for("role:tab[Workflows]")?;
    app.press("role:tab[Workflows]")?;
    app.wait_until("why the workflows are not read", WAIT, |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.starts_with("The workflows could not be read: "))
    })?;

    assert!(!app.shows("fast"));
    Ok(())
}

#[test]
fn the_workflows_are_read_once_the_stream_is_live() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            listed: Some(listed()),
            ..SceneProps::default()
        },
    );

    app.wait_for("role:tab[Workflows]")?;
    app.press("role:tab[Workflows]")?;
    app.wait_for("text:The workflows are read once the stream is live.")?;

    assert!(!app.shows("fast"));
    Ok(())
}

#[test]
fn on_a_narrow_window_a_section_shows_alone_and_menu_goes_back() -> Result<(), String> {
    let mut app = start(
        NARROW,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            listed: Some(listed()),
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Menu")?;
    app.press("text:Menu")?;
    app.wait_for("role:tab[Workflows]")?;
    app.press("role:tab[Workflows]")?;
    app.wait_for("text:One review, for a small change.")?;

    assert!(!app.shows("flow"));
    assert!(!app.shows("Find a run"));

    app.press("role:button[Menu]")?;
    app.wait_for("role:tab[Workflows]")?;

    assert!(app.shows("flow"));
    assert!(!app.shows("One review, for a small change."));

    app.press(RUNS)?;
    app.wait_for("text:Waits for you")?;

    assert_eq!(columns(&app), [false, true, false]);
    Ok(())
}

#[test]
fn on_a_narrow_window_an_arrow_in_the_menu_opens_the_next_section() -> Result<(), String> {
    let mut app = start(
        NARROW,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            listed: Some(listed()),
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Menu")?;
    app.press("text:Menu")?;
    app.wait_for(RUNS)?;
    // Tab goes to New run, then to the menu, at the entry open.
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("down")?;
    app.wait_for("text:One review, for a small change.")?;

    assert!(!app.shows("flow"));
    assert!(app.shows("Menu"));
    Ok(())
}

#[test]
fn the_menu_has_the_runs_the_workflows_and_the_settings() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("role:tab[Settings]")?;

    assert_eq!(app.screen().count("role:tab")?, 3);
    assert_eq!(
        shown(&app, &["Runs", "Workflows", "Settings"]),
        ["Runs", "Workflows", "Settings"]
    );
    Ok(())
}

#[test]
fn new_run_opens_the_start_of_a_run_and_keeps_the_run_open() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            listed: Some(listed()),
            ..SceneProps::default()
        },
    );

    app.wait_for("label:flow-3, Asks you a question")?;
    app.press("label:flow-3, Asks you a question")?;
    app.wait_for(&format!("text:{ASKING}"))?;
    app.press(NEW)?;
    app.wait_for("text:Issue or short name")?;

    // Two columns, and no entry of the menu is open: the start of a run is none of them.
    assert_eq!(columns(&app), [true, false, false]);
    assert!(!app.shows(ASKING));

    for entry in [RUNS, "role:tab[Workflows]", "role:tab[Settings]"] {
        assert!(!app.screen().selected(entry)?, "{entry}");
    }

    app.press(RUNS)?;
    app.wait_for(&format!("text:{ASKING}"))
}

#[test]
fn on_a_narrow_window_the_start_of_a_run_shows_alone_and_menu_goes_back() -> Result<(), String> {
    let mut app = start(
        NARROW,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            listed: Some(listed()),
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Menu")?;
    app.press("text:Menu")?;
    app.wait_for(NEW)?;
    app.press(NEW)?;
    app.wait_for("text:Issue or short name")?;

    assert!(!app.shows("flow"));

    app.press("role:button[Menu]")?;
    app.wait_for(NEW)?;

    assert!(!app.shows("Issue or short name"));
    Ok(())
}

/// The scene on the settings, with `parallel`, whose client calls `address` when it is given.
fn settings(width: f32, parallel: Parallel, address: Option<&str>) -> Result<Headless, String> {
    let mut app = start(
        width,
        SceneProps {
            runs: runs(),
            parallel: Some(parallel),
            feed: Feed::Live,
            address: address.map(str::to_owned),
            ..SceneProps::default()
        },
    );

    if width == NARROW {
        app.wait_for("text:Menu")?;
        app.press("text:Menu")?;
    }

    app.wait_for("role:tab[Settings]")?;
    app.press("role:tab[Settings]")?;
    app.wait_for("text:Runs at once")?;
    Ok(app)
}

/// The buttons of the count of runs at once.
const LESS: &str = "role:button[One run less at once]";
const MORE: &str = "role:button[One more run at once]";

/// The count of runs at once that the settings show.
fn at_once(app: &Headless) -> Result<Vec<String>, String> {
    app.screen().match_texts("id:count")
}

#[test]
fn the_settings_show_the_count_of_runs_at_once_and_the_way_back_to_the_default()
-> Result<(), String> {
    let app = settings(
        WIDE,
        Parallel {
            count: 3,
            default: 2,
        },
        None,
    )?;

    assert_eq!(at_once(&app)?, ["3"]);
    assert!(app.shows("Back to 2"));
    assert!(!app.shows("Waits for you"));
    assert!(app.shows("Forget the token"));

    let mut app = settings(
        WIDE,
        Parallel {
            count: 2,
            default: 2,
        },
        None,
    )?;

    assert!(!app.shows("Back to 2"));
    app.press(RUNS)?;
    app.wait_for("text:Waits for you")?;
    Ok(())
}

#[test]
fn a_refusal_of_flow_is_a_toast_until_it_is_dismissed() -> Result<(), String> {
    let mut app = settings(
        WIDE,
        Parallel {
            count: 3,
            default: 2,
        },
        None,
    )?;

    // Nothing answers the client of the scene.
    app.press("text:Back to 2")?;
    app.wait_for("role:button[Dismiss]")?;

    assert_eq!(app.screen().count("role:button[Dismiss]")?, 1);

    app.press("role:button[Dismiss]")?;
    app.wait_until("the toast gone", WAIT, |screen| {
        screen.count("role:button[Dismiss]") == Ok(0)
    })?;

    // The count stays: only the stream changes it.
    assert_eq!(at_once(&app)?, ["3"]);
    Ok(())
}

#[test]
fn on_a_narrow_window_the_settings_show_alone_and_menu_goes_back() -> Result<(), String> {
    let mut app = settings(
        NARROW,
        Parallel {
            count: 1,
            default: 1,
        },
        None,
    )?;

    assert!(!app.shows("flow"));
    assert!(app.shows("Settings"));

    app.press("role:button[Menu]")?;
    app.wait_for("role:tab[Settings]")?;

    assert!(!app.shows("Runs at once"));
    Ok(())
}

#[test]
fn the_search_is_framed_as_every_field_is() -> Result<(), String> {
    let theme = Theme::default();
    let mut app = start(WIDE, SceneProps::default());

    app.wait_for("label:Find a run")?;

    let style = app
        .screen()
        .view_style("label:Find a run")?
        .ok_or("no search")?;

    let edge = packed(theme.edge);
    // A veil of its edge.
    let ground = (edge & 0xffff_ff00) | 41;

    assert_eq!(
        (style.background_color, style.border_colors[0]),
        (Some(ground), edge)
    );
    Ok(())
}

#[test]
fn a_change_of_the_runs_does_not_read_the_workflows_again() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            listed: Some(listed()),
            // The first read fails: a second one would list them.
            refuses: vec![true],
            then: vec![runs()[1..].to_vec()],
            ..SceneProps::default()
        },
    );

    app.wait_for("role:tab[Workflows]")?;
    app.press("role:tab[Workflows]")?;
    app.wait_until("why the workflows are not read", WAIT, |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.starts_with("The workflows could not be read: "))
    })?;
    app.press("label:Change the runs")?;
    app.wait_until("the runs changed", WAIT, |screen| {
        screen.match_texts("role:radio[All]") == Ok(vec!["All5".to_owned()])
    })?;

    assert!(!app.shows("fast"));
    Ok(())
}

#[test]
fn the_places_are_boxes_up_to_four_and_a_count_past_it() -> Result<(), String> {
    let drawn = |count: u32| {
        let mut app = start(
            WIDE,
            SceneProps {
                runs: runs(),
                parallel: Some(Parallel { count, default: 2 }),
                feed: Feed::Live,
                ..SceneProps::default()
            },
        );

        app.wait_for("text:Places")?;

        let boxes = app.screen().count("id:place")?;
        let said = app
            .screen()
            .match_texts(&format!("label:2 of {count} places taken"))?;

        Ok::<_, String>((boxes, said))
    };

    assert_eq!(drawn(4)?, (4, vec!["Places2 of 4".to_owned()]));
    assert_eq!(drawn(5)?, (0, vec!["Places2 of 5".to_owned()]));
    Ok(())
}

#[test]
fn a_press_on_a_repository_opens_the_runs() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            listed: Some(listed()),
            ..SceneProps::default()
        },
    );

    app.wait_for("role:tab[Workflows]")?;
    app.press("role:tab[Workflows]")?;
    app.wait_for("text:One review, for a small change.")?;
    app.press("role:radio[api]")?;
    app.wait_for("label:Find a run")?;

    assert_eq!(app.screen().selected(RUNS), Ok(true));
    assert!(app.screen().selected("role:radio[api]")?);
    Ok(())
}

#[test]
fn each_entry_of_the_menu_draws_its_icon() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for(RUNS)?;

    assert_eq!(app.screen().count("id:icon")?, 3);
    Ok(())
}

#[test]
fn a_step_that_flow_refuses_changes_nothing_shown() -> Result<(), String> {
    let mut app = settings(
        WIDE,
        Parallel {
            count: 3,
            default: 2,
        },
        None,
    )?;

    // Nothing answers the client of the scene, and the toast says why.
    app.press(MORE)?;
    app.wait_for("text:the call `runs_set_parallel` got no response")?;
    app.wait_until("a step takes a press again", WAIT, |screen| {
        screen.enabled(MORE) == Ok(true)
    })?;

    assert_eq!(at_once(&app)?, ["3"]);
    Ok(())
}

#[test]
fn a_step_stays_from_0_to_16_unless_flow_has_more() -> Result<(), String> {
    for (count, less, more) in [
        (0, false, true),
        (1, true, true),
        (15, true, true),
        (16, true, false),
        (20, true, false),
    ] {
        let app = settings(WIDE, Parallel { count, default: 1 }, None)?;

        assert_eq!(at_once(&app)?, [count.to_string()]);
        assert_eq!(app.screen().enabled(LESS)?, less, "{count}");
        assert_eq!(app.screen().enabled(MORE)?, more, "{count}");
    }

    Ok(())
}

#[test]
fn no_count_is_given_while_the_stream_is_lost() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            parallel: Some(Parallel {
                count: 3,
                default: 2,
            }),
            feed: Feed::Live,
            cuts: true,
            ..SceneProps::default()
        },
    );

    app.wait_for("role:tab[Settings]")?;
    app.press("role:tab[Settings]")?;
    app.wait_for(MORE)?;
    assert!(app.screen().enabled(MORE)?);

    app.press("label:Change the stream")?;
    app.wait_for("text:Not live")?;

    for button in [LESS, MORE, "role:button[Back to 2]"] {
        assert!(!app.screen().enabled(button)?, "{button}");
    }

    assert_eq!(at_once(&app)?, ["3"]);
    Ok(())
}

#[test]
fn a_read_of_the_workflows_that_fails_shows_over_the_old_list() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            listed: Some(listed()),
            // The first read lists them, the second fails.
            refuses: vec![false, true],
            cuts: true,
            ..SceneProps::default()
        },
    );

    app.wait_for("role:tab[Workflows]")?;
    app.press("role:tab[Workflows]")?;
    app.wait_for("text:One review, for a small change.")?;
    // The stream is cut, then live again: the workflows are read again.
    app.press("label:Change the stream")?;
    app.press("label:Change the stream")?;
    app.wait_until("why the workflows are not read", WAIT, |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.starts_with("The workflows could not be read: "))
    })?;

    let texts = app.screen().texts();
    let at = |start: &str| texts.iter().position(|text| text.starts_with(start));

    assert!(
        at("The workflows could not be read: ") < at("fast"),
        "{texts:?}"
    );
    assert!(at("fast").is_some(), "{texts:?}");
    Ok(())
}

/// A made-up flow over HTTP, on a free port: it answers each `PUT /api/parallel` with the count asked, or its default
/// 2 for none, and keeps the counts asked, in order, an empty one for none. It holds its first answer until `release`
/// is sent, so that the test sees the call on its way.
struct Held {
    address: String,
    asked: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    release: std::sync::mpsc::Sender<()>,
}

impl Held {
    fn start() -> Self {
        use std::io::{BufRead, BufReader, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        let address = format!("http://{}", listener.local_addr().expect("its address"));
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (release, released) = std::sync::mpsc::channel::<()>();
        let kept = asked.clone();

        std::thread::spawn(move || {
            let mut first = true;

            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let mut reader = BufReader::new(stream.try_clone().expect("the connection"));

                // One connection may carry several requests.
                loop {
                    let mut line = String::new();

                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }

                    let count = line
                        .split_whitespace()
                        .nth(1)
                        .and_then(|target| target.split("count=").nth(1))
                        .unwrap_or_default()
                        .to_owned();

                    // The headers, up to the blank line: the request has no body.
                    loop {
                        let mut header = String::new();

                        if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                            break;
                        }
                    }

                    kept.lock()
                        .expect("no panic with the counts")
                        .push(count.clone());

                    if first {
                        first = false;
                        let _ = released.recv();
                    }

                    let shown = if count.is_empty() { "2" } else { &count };
                    let body = format!(r#"{{"count":{shown},"default":2}}"#);
                    let answer = format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                        body.len()
                    );

                    if (&stream).write_all(answer.as_bytes()).is_err() {
                        break;
                    }
                }
            }
        });

        Self {
            address,
            asked,
            release,
        }
    }

    /// The counts asked so far, in order.
    fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("no panic with the counts").clone()
    }
}

#[test]
fn the_buttons_take_nothing_while_a_call_is_on_its_way() -> Result<(), String> {
    let flow = Held::start();
    let mut app = settings(
        WIDE,
        Parallel {
            count: 4,
            default: 2,
        },
        Some(&flow.address),
    )?;

    app.press(MORE)?;
    app.wait_until("the call", WAIT, |_| flow.asked() == ["5"])?;

    for button in [LESS, MORE, "role:button[Back to 2]"] {
        assert!(!app.screen().enabled(button)?, "{button}");
    }

    flow.release.send(()).map_err(|error| error.to_string())?;
    app.wait_until("a step takes a press again", WAIT, |screen| {
        screen.enabled(LESS) == Ok(true)
    })?;

    // The scene has no stream: the count is the one that flow answered, and a step is from it.
    assert_eq!(at_once(&app)?, ["5"]);
    app.press(MORE)?;
    app.wait_until("the second call", WAIT, |_| flow.asked() == ["5", "6"])
}

/// The wait after which the panel of the changes reads them again, while its run is at work.
const AGAIN: Duration = Duration::from_secs(10);

/// The run at work among the made-up ones, and how many times its changes were asked.
const WORKING: &str = "label:flow-2, write, at work";
const CHANGES: &str = "runs_changes";

/// The shell in a window `width` wide, with the run at work open on its changes and its third file open in them. They
/// were read once, on a clock that only the test moves. Each later read finds one file more: `read-2.rs`, then
/// `read-3.rs`, and so on. `Change the runs` tells a change of each run, as the stream would.
fn on_the_changes(width: f32, calls: &Calls) -> Result<Headless, String> {
    let read = |n: u32| {
        let mut changes = changes();
        let path = format!("read-{n}.rs");

        changes
            .files
            .push(file(&path, FileChange::Added, 1, 0, Some(adding(&path, 1))));
        changes
    };
    let mut config = config(
        width,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            then: vec![runs(); 3],
            branch: (1..=9).map(read).collect(),
            calls: calls.clone(),
            ..SceneProps::default()
        },
    );

    config.clock = Clock::manual(SystemTime::now());

    let mut app = Headless::start(config).map_err(|error| error.to_string())?;

    app.pause_clock()?;
    app.wait_for(WORKING)?;
    app.press(WORKING)?;
    app.press("role:tab[Changes]")?;
    app.wait_for("label:read-1.rs")?;
    app.press("label:new.rs")?;
    app.wait_for("text:fn new() {}")?;
    assert_eq!(calls.of(CHANGES), 1);
    Ok(app)
}

/// With no one on the run, neither a change that the stream tells nor the wait asks flow for the changes.
fn asks_nothing(app: &mut Headless, calls: &Calls) -> Result<(), String> {
    let before = calls.of(CHANGES);

    app.press("label:Change the runs")?;
    assert_eq!(calls.of(CHANGES), before, "a change that the stream told");
    app.fast_forward(AGAIN)?;
    app.fast_forward(AGAIN)?;
    assert_eq!(calls.of(CHANGES), before, "the wait");
    Ok(())
}

#[test]
fn on_a_narrow_window_the_changes_are_read_only_while_the_run_shows() -> Result<(), String> {
    let calls = Calls::default();
    let mut app = on_the_changes(NARROW, &calls)?;

    // While it shows, the wait and a change that the stream tells each read them.
    app.fast_forward(AGAIN)?;
    app.wait_for("label:read-2.rs")?;
    app.press("label:Change the runs")?;
    app.wait_for("label:read-3.rs")?;
    assert_eq!(calls.of(CHANGES), 3);

    app.press(BACK)?;
    app.wait_for("text:Waits for you")?;
    asks_nothing(&mut app, &calls)?;

    // Nor over the side bar.
    app.press("text:Menu")?;
    app.wait_for("text:flow")?;
    app.fast_forward(AGAIN)?;
    assert_eq!(calls.of(CHANGES), 3);
    app.press(RUNS)?;
    app.wait_for(WORKING)?;

    // Back on the run, they are read at once, and the file that the user opened is still the one open.
    app.press(WORKING)?;
    app.wait_for("label:read-4.rs")?;
    assert_eq!(calls.of(CHANGES), 4);
    assert!(app.shows("fn new() {}"));
    assert!(app.screen().selected("label:new.rs")?);
    Ok(())
}

/// The run stays open when a window gets narrow on the list of the runs: nothing is read until it shows again.
#[test]
fn a_window_that_gets_narrow_on_the_list_stops_the_reads() -> Result<(), String> {
    let calls = Calls::default();
    let mut app = on_the_changes(WIDE, &calls)?;

    // The user is at the runs, beside the run.
    app.press(RUNS)?;
    app.fast_forward(AGAIN)?;
    app.wait_for("label:read-2.rs")?;
    app.set_viewport(size(px(NARROW), px(960.0)))?;
    app.wait_for("text:Menu")?;
    assert!(app.shows("Waits for you"));
    asks_nothing(&mut app, &calls)?;

    app.set_viewport(size(px(WIDE), px(960.0)))?;
    app.wait_for("label:read-3.rs")?;
    assert_eq!(calls.of(CHANGES), 3);
    assert!(app.screen().selected("label:new.rs")?);
    Ok(())
}

/// The open run goes as another section opens, with its panels: they read nothing, on a wide window too.
#[test]
fn another_section_stops_the_reads() -> Result<(), String> {
    let calls = Calls::default();
    let mut app = on_the_changes(WIDE, &calls)?;

    for (entry, title) in [
        ("role:tab[Settings]", "text:Runs at once"),
        ("role:button[New run]", "text:What to do"),
    ] {
        app.press(entry)?;
        app.wait_for(title)?;
        asks_nothing(&mut app, &calls)?;
    }

    Ok(())
}

/// A page in a hidden tab of the browser, or a window minimized, has no one on it. One that lost the focus still shows.
#[test]
fn a_page_in_the_background_stops_the_reads() -> Result<(), String> {
    let calls = Calls::default();
    let mut app = on_the_changes(WIDE, &calls)?;

    app.set_environment("the page is hidden", |environment| {
        environment.lifecycle = Lifecycle::Background;
    })?;
    asks_nothing(&mut app, &calls)?;

    app.set_environment("the page shows, without the focus", |environment| {
        environment.lifecycle = Lifecycle::Inactive;
    })?;
    app.wait_for("label:read-2.rs")?;
    app.fast_forward(AGAIN)?;
    app.wait_for("label:read-3.rs")?;
    assert_eq!(calls.of(CHANGES), 3);
    assert!(app.screen().selected("label:new.rs")?);
    Ok(())
}

/// The findings are read under the same rule. Their read asks for the workflow of the run first, which the made-up flow
/// has not: it ends there, and that call alone tells it.
#[test]
fn on_a_narrow_window_the_findings_are_read_only_while_the_run_shows() -> Result<(), String> {
    const WORKFLOW: &str = "workflows_show";
    let calls = Calls::default();
    let mut app = on_the_changes(NARROW, &calls)?;
    let before = calls.of(WORKFLOW);

    app.press("role:tab[Findings]")?;
    assert_eq!(calls.of(WORKFLOW), before + 1);

    app.press(BACK)?;
    app.press("label:Change the runs")?;
    assert_eq!(calls.of(WORKFLOW), before + 1);

    app.press(WORKING)?;
    assert_eq!(calls.of(WORKFLOW), before + 2);
    Ok(())
}

/// How many times the screen says that the stream is not live, and why.
fn cuts(app: &Headless) -> (usize, usize) {
    let texts = app.screen().texts();
    let count = |said: &str| texts.iter().filter(|text| **text == said).count();

    (count("Not live"), count("the test cut it"))
}

#[test]
fn on_a_narrow_window_the_open_column_says_that_the_stream_is_lost() -> Result<(), String> {
    let mut app = start(
        NARROW,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            listed: Some(listed()),
            cuts: true,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Menu")?;
    assert!(!app.shows("Connection"), "nothing to say while it is live");

    // The runs, then the run open.
    app.press("label:Change the stream")?;
    app.wait_for("text:Not live")?;
    assert_eq!(cuts(&app), (1, 1));
    app.press("label:flow-3, Asks you a question")?;
    app.wait_for(&format!("text:{ASKING}"))?;
    assert_eq!(cuts(&app), (1, 1));

    // The side bar says it already: once.
    app.press(BACK)?;
    app.press("role:button[Menu]")?;
    app.wait_for(RUNS)?;
    assert_eq!(cuts(&app), (1, 1));

    // The page of each other section.
    for section in ["role:tab[Workflows]", "role:tab[Settings]", NEW] {
        app.press(section)?;
        app.wait_for("role:button[Menu]")?;
        assert_eq!(cuts(&app), (1, 1), "{section}");
        app.press("role:button[Menu]")?;
        app.wait_for(RUNS)?;
    }

    // Live again, no column says it.
    app.press(RUNS)?;
    app.wait_for("text:Not live")?;
    app.press("label:Change the stream")?;
    app.wait_for_gone("text:Not live", WAIT)?;
    assert!(!app.shows("Connection"));
    Ok(())
}

#[test]
fn on_a_wide_window_the_side_bar_alone_says_that_the_stream_is_lost() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            cuts: true,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Live")?;
    app.press("label:Change the stream")?;
    app.wait_for("text:Not live")?;
    assert_eq!(cuts(&app), (1, 1));
    Ok(())
}

/// The shell in a window `width` wide, with a run that asks open.
fn asks_in(width: f32) -> Result<Headless, String> {
    let options = ["In the page, for as long as it is open", "Nowhere"];
    let asked = question("Where does the token stay?", &options);
    let detail = detail_of(Status::Asking, vec![asked]);
    let mut app = start(
        width,
        SceneProps {
            runs: runs(),
            detail: Some(detail),
            listed: Some(listed()),
            feed: Feed::Live,
            cuts: true,
            ..SceneProps::default()
        },
    );

    app.wait_for(SEND)?;
    Ok(app)
}

/// Whether `part` leaves `whole` on neither side.
fn is_within(part: Bounds<Points>, whole: Bounds<Points>) -> bool {
    part.left() >= whole.left() && part.right() <= whole.right()
}

/// The button that answers the questions of the open run.
const SEND: &str = "role:button[Send the answer]";

/// The button that shows the side bar.
const MENU: &str = "role:button[Menu]";

/// Which of the side bar, the runs and the open run show, with a run open.
fn beside(app: &Headless) -> [bool; 3] {
    [
        app.shows("flow"),
        app.shows("Waits for you"),
        app.shows(ASKING),
    ]
}

#[test]
fn a_window_with_no_room_for_three_columns_shows_the_runs_and_the_open_run() -> Result<(), String> {
    for (width, is_three) in [
        (600.0, false),
        (700.0, false),
        (899.0, false),
        (900.0, true),
    ] {
        let app = asks_in(width)?;
        let bounds = |selector: &str| {
            let layout = app.screen().layout(selector)?;

            layout
                .map(|layout| layout.bounds)
                .ok_or_else(|| format!("no {selector} in {width}"))
        };

        assert_eq!(beside(&app), [is_three, true, true], "{width}");
        assert_eq!(app.screen().count(MENU)?, usize::from(!is_three), "{width}");

        let (open, panel, send) = (bounds("id:open")?, bounds("id:question")?, bounds(SEND)?);

        assert!(open.size.width >= px(300.0), "{width}: {open:?}");
        assert_eq!(open.right(), px(width));
        assert!(is_within(panel, open), "{width}: {panel:?} in {open:?}");
        assert!(is_within(send, panel), "{width}: {send:?} in {panel:?}");

        let tabs = ["Story", "Changes", "Findings"];
        let tops: Vec<Points> = tabs
            .iter()
            .map(|tab| Ok(bounds(&format!("role:tab[{tab}]"))?.top()))
            .collect::<Result<_, String>>()?;

        assert!(tops.iter().all(|top| *top == tops[0]), "{width}: {tops:?}");
    }

    Ok(())
}

/// The line `nth` between two columns.
fn line(nth: usize) -> String {
    format!("role:splitter[Resize the columns] >> nth={nth}")
}

/// Pulls the line `nth` between two columns by `points` to the right.
fn pull(app: &mut Headless, nth: usize, points: f32) -> Result<(), String> {
    app.drag(
        &line(nth),
        point(px(points), px(0.0)),
        DragOptions::default(),
    )
}

/// How wide the column `id` is.
fn wide(app: &Headless, id: &str) -> Result<f32, String> {
    let layout = app.screen().layout(id)?.ok_or_else(|| format!("no {id}"))?;

    Ok(layout.bounds.size.width.0)
}

/// The shell in a window `width` wide, on the widths that `storage` keeps, as the UI opens again.
fn opened_on(width: f32, storage: &Arc<MemoryStorage>) -> Result<Headless, String> {
    let mut config = config(
        width,
        SceneProps {
            runs: runs(),
            listed: Some(listed()),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    config.storage = Some(storage.clone());

    let mut app = Headless::start(config).map_err(|why| why.to_string())?;

    app.wait_for("id:runs")?;
    Ok(app)
}

/// How wide the side bar and the runs are, once they show.
fn widths(app: &Headless) -> Result<(f32, f32), String> {
    Ok((wide(app, "id:side")?, wide(app, "id:runs")?))
}

/// A storage that keeps `kept` as the widths of the columns.
fn keeping(kept: &str) -> Arc<MemoryStorage> {
    MemoryStorage::new([("widths".to_owned(), kept.to_owned())])
}

#[test]
fn a_line_pulled_gives_a_width_that_the_ui_finds_again() -> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let mut app = opened_on(WIDE, &storage)?;

    assert_eq!(widths(&app)?, (224.0, 300.0));
    pull(&mut app, 1, 80.0)?;
    assert_eq!(widths(&app)?, (224.0, 380.0));
    assert_eq!(widths(&opened_on(WIDE, &storage)?)?, (224.0, 380.0));

    // What the side bar takes comes from the runs beside it.
    pull(&mut app, 0, 50.0)?;
    assert_eq!(widths(&app)?, (274.0, 330.0));
    assert_eq!(widths(&opened_on(WIDE, &storage)?)?, (274.0, 330.0));
    Ok(())
}

/// Only two columns show: each width is given to its own.
#[test]
fn a_line_pulled_between_two_columns_gives_the_width_of_its_own() -> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let mut app = opened_on(700.0, &storage)?;

    // The runs, then the side bar in their place, which is as wide.
    pull(&mut app, 0, 40.0)?;
    assert_eq!(wide(&app, "id:runs")?, 340.0);
    app.press(MENU)?;
    app.wait_for(RUNS)?;
    assert_eq!(wide(&app, "id:side")?, 340.0);
    pull(&mut app, 0, 10.0)?;
    app.press(BACK)?;
    app.wait_for(MENU)?;
    assert_eq!(wide(&app, "id:runs")?, 350.0);

    // The side bar beside a page has its own width.
    app.press(MENU)?;
    app.press("role:tab[Settings]")?;
    app.wait_for("text:The token")?;
    assert_eq!(wide(&app, "id:side")?, 224.0);
    pull(&mut app, 0, -20.0)?;
    assert_eq!(wide(&app, "id:side")?, 204.0);

    // A window that narrows, to one column and back, gives nothing.
    for width in [600.0, NARROW, 390.0, 900.0] {
        app.set_viewport(size(px(width), px(960.0)))?;
    }

    assert_eq!(widths(&opened_on(WIDE, &storage)?)?, (204.0, 350.0));
    Ok(())
}

/// The window has no room for the widths kept: a column that gives way takes nothing back, and its line stays on its
/// edge.
#[test]
fn the_line_of_a_window_with_no_room_for_the_widths_moves_its_own_column_alone()
-> Result<(), String> {
    let storage = keeping("360 520");
    let mut app = opened_on(1_000.0, &storage)?;

    assert_eq!(widths(&app)?, (360.0, 338.0));
    pull(&mut app, 1, -60.0)?;
    assert_eq!(widths(&app)?, (360.0, 278.0));

    for (nth, column) in ["id:side", "id:runs"].into_iter().enumerate() {
        let edge = app.screen().layout(column)?.ok_or("no column")?;
        let line = app.screen().layout(&line(nth))?.ok_or("no line")?;
        let (edge, middle) = (edge.bounds.right().0, line.bounds.center().x.0);

        assert!((middle - edge).abs() <= 1.0, "{column}: {middle} on {edge}");
    }

    assert_eq!(widths(&opened_on(WIDE, &storage)?)?, (360.0, 278.0));
    Ok(())
}

/// What the user chose for the runs is not what a narrow window left them.
#[test]
fn a_line_pulled_in_a_narrow_window_leaves_the_runs_the_width_chosen_for_them() -> Result<(), String>
{
    let storage = keeping("360 520");
    let mut app = opened_on(900.0, &storage)?;

    pull(&mut app, 0, -50.0)?;
    assert_eq!(widths(&app)?, (308.0, 290.0));
    app.set_viewport(size(px(WIDE), px(960.0)))?;
    assert_eq!(widths(&app)?, (308.0, 520.0));
    assert_eq!(widths(&opened_on(WIDE, &storage)?)?, (308.0, 520.0));
    Ok(())
}

#[test]
fn widths_that_cannot_be_read_are_the_first_ones() -> Result<(), String> {
    for kept in ["", "wide", "NaN 300", "inf 300", "20 300", "224 2000"] {
        let app = opened_on(WIDE, &keeping(kept))?;

        assert_eq!(widths(&app)?, (224.0, 300.0), "{kept:?}");
    }

    Ok(())
}

#[test]
fn a_line_says_what_it_moves_and_the_arrow_keys_move_it() -> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let mut app = opened_on(700.0, &storage)?;

    assert_eq!(app.screen().count("label:Resize the columns")?, 1);

    // The line is the last stop of the keys, before the first one again.
    app.press_key("shift+tab")?;
    app.press_key("right")?;
    assert_eq!(wide(&app, "id:runs")?, 310.0);
    assert_eq!(widths(&opened_on(WIDE, &storage)?)?, (224.0, 310.0));
    Ok(())
}

#[test]
fn a_compact_window_has_no_line_and_its_column_takes_all_of_it() -> Result<(), String> {
    for width in [390.0, NARROW, 599.0] {
        let mut app = opened_on(width, &MemoryStorage::new([]))?;
        let alone = |app: &Headless, id: &str| -> Result<(), String> {
            assert_eq!(wide(app, id)?, width, "{id}");
            assert_eq!(app.screen().count("role:splitter")?, 0, "{id}");
            Ok(())
        };

        alone(&app, "id:runs")?;
        app.press("label:flow-3, Asks you a question")?;
        app.wait_for(BACK)?;
        alone(&app, "id:open")?;
        app.press(BACK)?;
        app.press(MENU)?;
        app.wait_for(RUNS)?;
        alone(&app, "id:side")?;
    }

    Ok(())
}

/// Further than any line goes.
const FAR: f32 = 230.0;

/// Narrows the window of `app` to each of `widths`, where the last column keeps its least width, up to the edge.
fn narrows(app: &mut Headless, widths: &[f32]) -> Result<(), String> {
    for width in widths {
        app.set_viewport(size(px(*width), px(960.0)))?;

        let open = app.screen().layout("id:open")?.ok_or("no column")?.bounds;

        assert!(open.size.width >= px(300.0), "{width}: {open:?}");
        assert_eq!(open.right(), px(*width), "{width}");
    }

    Ok(())
}

/// Whichever line is pulled first, as far as it goes, and as the window narrows after.
#[test]
fn the_last_of_three_columns_keeps_its_width_whatever_is_pulled() -> Result<(), String> {
    for width in [WIDE, 960.0, 900.0] {
        for lines in [[0, 1], [1, 0]] {
            let mut app = asks_in(width)?;

            for line in lines {
                pull(&mut app, line, FAR)?;
                assert!(wide(&app, "id:open")? >= 300.0, "{width}: {lines:?}");
            }

            narrows(&mut app, &[width, 900.0, 700.0, 600.0])?;
        }
    }

    Ok(())
}

#[test]
fn the_last_of_two_columns_keeps_its_width_whatever_is_pulled() -> Result<(), String> {
    for width in [700.0, 600.0] {
        let mut app = asks_in(width)?;

        pull(&mut app, 0, FAR)?;
        narrows(&mut app, &[width, 600.0])?;
    }

    // The page of another section, beside the side bar.
    for width in [WIDE, 700.0, 600.0] {
        let mut app = asks_in(WIDE)?;

        app.press("role:tab[Settings]")?;
        app.wait_for("text:The token")?;
        app.set_viewport(size(px(width), px(960.0)))?;
        pull(&mut app, 0, FAR)?;
        narrows(&mut app, &[width, 600.0])?;
    }

    Ok(())
}

#[test]
fn the_keys_follow_the_menu_in_the_place_of_the_runs() -> Result<(), String> {
    let mut app = asks_in(700.0)?;

    app.press_key("tab")?;

    for shown in [RUNS, MENU, RUNS] {
        app.press_key("enter")?;
        app.wait_for(shown)?;
    }

    app.back()?;
    app.wait_for(MENU)?;
    app.press_key("enter")?;
    app.wait_for(RUNS)
}

/// Escape goes to what is above first: the dialog, then the side bar in the place of the runs. With nothing above,
/// nsh's platforms go back on Escape, and the headless engine on `back` alone.
#[test]
fn escape_closes_the_dialog_before_the_menu_behind_it() -> Result<(), String> {
    let mut app = asks_in(700.0)?;
    let asked = "id:asked";

    app.press(MENU)?;
    app.wait_for(RUNS)?;
    app.press("role:button[Stop]")?;
    app.wait_for(asked)?;
    app.press_key("escape")?;
    app.wait_for_gone(asked, WAIT)?;
    assert_eq!(beside(&app), [true, false, true]);

    app.back()?;
    app.wait_for(MENU)?;
    assert_eq!(beside(&app), [false, true, true]);
    Ok(())
}

/// The side bar is the same one in each section: the keys stay on the repository that they check, which opens the runs.
#[test]
fn the_arrows_go_through_the_repositories_from_another_section() -> Result<(), String> {
    for width in [WIDE, 700.0] {
        for section in ["role:tab[Workflows]", "role:tab[Settings]", NEW] {
            let mut app = asks_in(width)?;

            if width < 900.0 {
                app.press(MENU)?;
            }

            app.press(section)?;
            app.wait_for_gone(&format!("text:{ASKING}"), WAIT)?;

            // Tab goes to New run, to the menu, then to the repositories, at the one checked.
            for _ in 0..3 {
                app.press_key("tab")?;
            }

            for repo in ["api", "flow"] {
                app.press_key("down")?;
                app.wait_until(repo, WAIT, |screen| {
                    screen.selected(&format!("role:radio[{repo}]")) == Ok(true)
                })?;
            }

            assert!(app.shows(ASKING), "{width}: {section}");
            app.press_key("up")?;
            app.wait_until("api again", WAIT, |screen| {
                screen.selected("role:radio[api]") == Ok(true)
            })?;
        }
    }

    Ok(())
}

/// The menu too: an arrow opens the next section, and the next one after it.
#[test]
fn the_arrows_go_through_the_menu_on_a_wide_window() -> Result<(), String> {
    let mut app = asks_in(WIDE)?;

    // Tab goes to New run, then to the menu, at the section open.
    for _ in 0..2 {
        app.press_key("tab")?;
    }

    for section in ["Workflows", "Settings"] {
        app.press_key("down")?;
        app.wait_until(section, WAIT, |screen| {
            screen.selected(&format!("role:tab[{section}]")) == Ok(true)
        })?;
    }

    Ok(())
}

/// From the page of another section, on a window that was compact: with the side bar shown alone, or with the page.
#[test]
fn a_press_on_a_repository_shows_its_runs_on_a_window_that_was_compact() -> Result<(), String> {
    for shows_menu in [true, false] {
        let mut app = settings(
            NARROW,
            Parallel {
                count: 1,
                default: 1,
            },
            None,
        )?;

        if shows_menu {
            app.press(MENU)?;
            app.wait_for(RUNS)?;
        }

        app.set_viewport(size(px(700.0), px(960.0)))?;
        app.wait_for("role:radio[api]")?;
        app.press("role:radio[api]")?;
        app.wait_for(MENU)?;
        assert!(app.shows("api-6"));
        assert!(!app.shows("flow"), "the side bar is over the runs");

        // Compact again, the runs are the column that shows.
        app.set_viewport(size(px(NARROW), px(960.0)))?;
        app.wait_for(MENU)?;
        assert!(app.shows("api-6"));
    }

    Ok(())
}

#[test]
fn a_menu_left_open_closes_as_the_window_gets_room_for_three_columns() -> Result<(), String> {
    let mut app = asks_in(700.0)?;

    app.press(MENU)?;
    app.wait_for(BACK)?;
    app.set_viewport(size(px(1_000.0), px(960.0)))?;
    app.wait_for("text:Waits for you")?;
    app.set_viewport(size(px(700.0), px(960.0)))?;
    app.wait_for(MENU)?;
    assert_eq!(beside(&app), [false, true, true]);
    Ok(())
}

/// The open run is never made again: what it shows stays.
#[test]
fn the_open_tab_stays_as_the_side_bar_comes_and_goes() -> Result<(), String> {
    const TAB: &str = "role:tab[Findings]";

    let mut app = asks_in(899.0)?;
    let made = app.screen().id(SEND)?;
    let stays = |app: &Headless| -> Result<(), String> {
        assert!(app.screen().selected(TAB)?);
        assert_eq!(app.screen().id(SEND)?, made);
        Ok(())
    };

    app.press(TAB)?;
    app.press(MENU)?;
    app.wait_for(RUNS)?;
    stays(&app)?;

    for (width, shown) in [(900.0, RUNS), (700.0, MENU)] {
        app.set_viewport(size(px(width), px(960.0)))?;
        app.wait_for(shown)?;
        stays(&app)?;
    }

    app.press(MENU)?;
    app.press(BACK)?;
    app.wait_for("text:Waits for you")?;
    stays(&app)
}

#[test]
fn the_menu_takes_the_place_of_the_runs_until_something_is_chosen() -> Result<(), String> {
    let mut app = asks_in(700.0)?;
    let opened = |app: &mut Headless| -> Result<(), String> {
        app.press(MENU)?;
        app.wait_for(RUNS)?;
        assert_eq!(beside(app), [true, false, true]);
        Ok(())
    };

    // Back to the runs with nothing chosen: by the button, by the entry already open, by Escape.
    for back in [BACK, RUNS] {
        opened(&mut app)?;
        app.press(back)?;
        app.wait_for(MENU)?;
        assert_eq!(beside(&app), [false, true, true], "{back}");
    }

    opened(&mut app)?;
    app.back()?;
    app.wait_for(MENU)?;
    assert_eq!(beside(&app), [false, true, true]);

    // A repository shows its runs.
    opened(&mut app)?;
    app.press("role:radio[api]")?;
    app.wait_for(MENU)?;
    assert!(app.shows("api-6"));
    assert!(!app.shows("flow-5"));

    // Another section has the side bar beside its page, and the runs come back without the menu.
    for section in ["role:tab[Workflows]", NEW] {
        opened(&mut app)?;
        app.press(section)?;
        app.wait_for_gone(&format!("text:{ASKING}"), WAIT)?;
        assert!(app.shows("flow"), "{section}");
        assert_eq!(app.screen().count(MENU)?, 0, "{section}");
        app.press(RUNS)?;
        app.wait_for(MENU)?;
        assert_eq!(app.screen().count(RUNS)?, 0, "{section}");
    }

    Ok(())
}

#[test]
fn an_arrow_in_the_repositories_keeps_the_menu_in_the_place_of_the_runs() -> Result<(), String> {
    let mut app = asks_in(700.0)?;

    app.press(MENU)?;
    app.wait_for("role:radio[All]")?;
    // Tab goes to Runs, to New run, to the menu, then to the repositories, at the one checked.
    for _ in 0..4 {
        app.press_key("tab")?;
    }

    app.press_key("down")?;
    app.wait_until("a repository is checked", WAIT, |screen| {
        screen.selected("role:radio[All]") == Ok(false)
    })?;

    assert_eq!(beside(&app), [true, false, true]);
    Ok(())
}

#[test]
fn the_runs_say_that_the_stream_is_lost_while_the_side_bar_is_hidden() -> Result<(), String> {
    let mut app = asks_in(700.0)?;

    app.press("label:Change the stream")?;
    app.wait_for("id:runs >> text:Not live")?;
    assert_eq!(cuts(&app), (1, 1));

    // The side bar says it in their place.
    app.press(MENU)?;
    app.wait_for(RUNS)?;
    assert_eq!(cuts(&app), (1, 1));

    // With room for the three, it alone does.
    app.press(BACK)?;
    app.set_viewport(size(px(900.0), px(960.0)))?;
    app.wait_for(RUNS)?;
    assert_eq!(cuts(&app), (1, 1));
    assert_eq!(app.screen().count("id:runs >> text:Not live")?, 0);
    Ok(())
}
