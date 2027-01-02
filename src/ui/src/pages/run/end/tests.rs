//! Stop and Clean of the open run, on made-up runs, on nsh's headless engine.

use std::net::TcpListener;
use std::time::SystemTime;

use flow_api::{Run, Status};
use nsh_core::prelude::*;
use nsh_core::time::Clock;
use nsh_testing::{Headless, WAIT};

use crate::scene::{LATE, SceneProps, config, run, shown, start};
use crate::store::Feed;

/// The width of a window with room for every column.
const WIDE: f32 = 1440.0;

/// The scene, with the run open that does `status`, in the worktree `/work/flow-3`, its stream `feed`.
fn open(status: Status, feed: Feed) -> Headless {
    let mut detail = shown(status, Vec::new());

    detail.worktree = Some("/work/flow-3".to_owned());

    start(
        WIDE,
        SceneProps {
            detail: Some(detail),
            feed,
            ..SceneProps::default()
        },
    )
}

/// The dialog that asks once more.
const DIALOG: &str = "role:alertdialog";

/// Waits for the dialog `title`, and gives what it says, as it shows and as a screen reader hears it.
fn asked(app: &mut Headless, title: &str) -> Result<String, String> {
    let named = format!("{DIALOG}[{title}]");

    app.wait_for(&format!("{named} >> text:{title}"))?;

    let said = app.screen().accessibility_description(&named)?;
    let said = said.ok_or("no description")?;

    app.wait_for(&format!("{named} >> text:{said}"))?;
    Ok(said)
}

/// Presses the button `name` of the dialog, which goes away.
fn choose(app: &mut Headless, name: &str) -> Result<(), String> {
    app.press(&format!("{DIALOG} >> role:button[{name}]"))?;
    app.wait_for_gone(DIALOG, WAIT)
}

/// The scene of a run at work, its changes `then` and the cuts of its stream [`LATE`] after their press, on a clock that
/// only the test moves.
fn late(then: Vec<Vec<Run>>) -> Result<Headless, String> {
    let mut config = config(
        WIDE,
        SceneProps {
            detail: Some(shown(Status::Working, Vec::new())),
            feed: Feed::Live,
            then,
            cuts: true,
            late: true,
            ..SceneProps::default()
        },
    );

    config.clock = Clock::manual(SystemTime::now());
    Headless::start(config).map_err(|error| error.to_string())
}

#[test]
fn stop_asks_once_more_then_calls_flow() -> Result<(), String> {
    let mut app = open(Status::Working, Feed::Live);

    app.wait_for("role:button[Stop]")?;
    assert!(!app.shows("Clean"));

    app.press("role:button[Stop]")?;
    assert_eq!(
        asked(&mut app, "Stop flow-3 for good?")?,
        "The run and its agents stop for good: it cannot go on. Its branch, its worktree and its pull request stay."
    );

    // Kept, it calls nothing.
    choose(&mut app, "Keep it going")?;
    assert!(!app.shows("Stopping…"));
    assert_eq!(app.screen().count("role:alert")?, 0);

    // Chosen, it calls flow, which nothing answers here: the refusal is a toast.
    app.press("role:button[Stop]")?;
    choose(&mut app, "Stop it for good")?;
    app.wait_for("role:alert")?;
    app.wait_for("role:button[Stop]")
}

/// It goes on with no agent: it stops, and is cleaned only once it is over.
#[test]
fn a_run_whose_pull_request_waits_says_so_and_stops() -> Result<(), String> {
    let link = "https://example.com/a-rather-long-name-of-an-owner/and-of-a-repository/pull/123";
    let ready = Status::Ready {
        link: link.to_owned(),
    };

    for (status, says) in [
        (Status::Waiting, "Waiting for its checks".to_owned()),
        (ready, format!("Ready to be merged: {link}")),
    ] {
        let mut app = open(status, Feed::Live);

        app.wait_for("role:button[Stop]")?;
        assert!(!app.shows("Clean"));
        assert!(!app.shows("Restart its task"));

        // Whole in its row, and in its heading, with for how long.
        app.wait_for(&format!("text:{says}"))?;

        let texts = app.screen().texts();

        assert!(
            texts
                .iter()
                .any(|text| text.starts_with(&format!("{says}, for "))),
            "{texts:?}"
        );
    }

    Ok(())
}

#[test]
fn an_action_chosen_once_the_stream_is_lost_says_that_nothing_was_sent() -> Result<(), String> {
    for (chosen, toasts) in [("Keep it going", 0), ("Stop it for good", 1)] {
        let mut app = late(Vec::new())?;

        app.wait_for("role:button[Stop]")?;
        app.press("label:Change the stream")?;
        app.press("role:button[Stop]")?;
        app.wait_for(DIALOG)?;
        app.fast_forward(LATE)?;
        app.wait_for("text:Not live")?;
        choose(&mut app, chosen)?;

        // Kept, there is nothing to say.
        let said = "role:alert[Nothing was sent: the stream of flow is not live.]";

        assert_eq!(app.screen().count(said)?, toasts, "{chosen}");
        assert_eq!(app.screen().count("role:alert")?, toasts, "{chosen}");
        assert!(app.shows("Stop"));
    }

    Ok(())
}

#[test]
fn what_the_user_chooses_outlives_the_part_that_asked() -> Result<(), String> {
    let mut app = late(vec![vec![run("flow-4", "#4", Status::Working)]])?;

    app.wait_for("role:button[Stop]")?;
    app.press("label:Change the runs")?;
    app.press("role:button[Stop]")?;
    app.wait_for(DIALOG)?;

    // The run leaves the list while the dialog asks: the part that asked is gone, and the call is still made.
    app.fast_forward(LATE)?;
    app.wait_for_gone("role:button[Stop]", WAIT)?;
    choose(&mut app, "Stop it for good")?;
    app.wait_for("role:alert")
}

#[test]
fn clean_says_first_what_it_removes() -> Result<(), String> {
    let mut app = open(Status::Stopped, Feed::Live);

    app.wait_for("role:button[Clean]")?;
    assert!(!app.shows("Stop"));

    app.press("role:button[Clean]")?;

    let removes = asked(&mut app, "Clean flow-3?")?;

    assert!(
        removes.contains("/work/flow-3, is removed if flow made it"),
        "{removes}"
    );
    assert!(removes.ends_with("its journal is kept."), "{removes}");

    choose(&mut app, "Clean it")?;
    app.wait_for("role:alert")
}

/// What the dialog says scrolls when the window is too low for it, and its buttons stay.
#[test]
fn the_dialog_is_in_the_middle_of_the_window_and_holds_in_it() -> Result<(), String> {
    let mut app = open(Status::Stopped, Feed::Live);

    app.wait_for("role:button[Clean]")?;
    app.press("role:button[Clean]")?;
    app.wait_for(DIALOG)?;

    for (width, height) in [(WIDE, 960.0), (360.0, 960.0), (360.0, 180.0)] {
        app.set_viewport(size(px(width), px(height)))?;

        let bounds = |selector: &str| {
            let layout = app.screen().layout(selector)?;

            layout
                .map(|layout| layout.bounds)
                .ok_or_else(|| format!("no {selector}"))
        };
        let (card, action) = (bounds("id:asked")?, bounds("role:button[Clean it]")?);
        let middle = card.center();

        assert!((middle.x.0 - width / 2.0).abs() <= 1.0, "{width}: {card:?}");
        assert!(
            (middle.y.0 - height / 2.0).abs() <= 1.0,
            "{height}: {card:?}"
        );
        assert!(
            card.top() >= px(0.0) && card.bottom() <= px(height),
            "{card:?}"
        );
        assert!(
            action.bottom() <= card.bottom(),
            "{height}: {action:?} in {card:?}"
        );
    }

    Ok(())
}

#[test]
fn an_ended_run_is_cleaned_too() -> Result<(), String> {
    let mut app = open(Status::Ended, Feed::Live);

    app.wait_for("role:button[Clean]")?;
    Ok(())
}

#[test]
fn nothing_ends_a_run_while_the_stream_is_lost() -> Result<(), String> {
    let mut app = open(Status::Working, Feed::Lost("a cut".to_owned()));

    app.wait_for("role:button[Stop]")?;
    assert!(!app.screen().enabled("role:button[Stop]")?);
    Ok(())
}

/// The button keeps its name while the dialog asks: nothing is on its way yet.
#[test]
fn a_second_press_while_the_user_chooses_asks_nothing() -> Result<(), String> {
    let mut app = open(Status::Working, Feed::Live);

    app.wait_for("role:button[Stop]")?;
    app.press("role:button[Stop]")?;
    app.wait_for(DIALOG)?;
    assert!(!app.shows("Stopping…"));

    assert!(app.press("role:button[Stop]").is_err());
    assert_eq!(app.screen().count(DIALOG)?, 1);
    choose(&mut app, "Keep it going")?;
    assert_eq!(app.screen().count(DIALOG)?, 0);
    assert_eq!(app.screen().count("role:alert")?, 0);
    assert!(app.screen().enabled("role:button[Stop]")?);
    Ok(())
}

#[test]
fn only_the_button_of_the_action_chooses_it() -> Result<(), String> {
    let mut app = open(Status::Working, Feed::Live);
    let is_asked = |app: &Headless| app.screen().count(DIALOG) == Ok(1);

    app.wait_for("role:button[Stop]")?;
    app.press("role:button[Stop]")?;
    app.wait_for(DIALOG)?;

    // A Return or a space too many.
    app.press_key("enter")?;
    app.press_key("space")?;
    assert!(is_asked(&app));

    // A press beside the card.
    assert!(app.press("id:scrim").is_err());
    assert!(is_asked(&app));

    app.press_key("escape")?;
    app.wait_for_gone(DIALOG, WAIT)?;
    assert!(app.shows("Stop"));
    assert_eq!(app.screen().count("role:alert")?, 0);
    Ok(())
}

#[test]
fn an_action_on_its_way_stays_so_while_the_run_changes() -> Result<(), String> {
    let mut detail = shown(Status::Working, Vec::new());
    let mut asking = detail.run.clone();

    detail.worktree = Some("/work/flow-3".to_owned());
    asking.status = Status::Asking;
    asking.since = "2026-12-23T10:09:05Z".to_owned();

    // A flow that never answers.
    let flow = TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
    let address = flow.local_addr().map_err(|error| error.to_string())?;
    let mut app = start(
        WIDE,
        SceneProps {
            detail: Some(detail),
            feed: Feed::Live,
            address: Some(format!("http://{address}")),
            then: vec![vec![asking]],
            ..SceneProps::default()
        },
    );

    app.wait_for("role:button[Stop]")?;
    app.press("role:button[Stop]")?;
    app.wait_for(DIALOG)?;
    choose(&mut app, "Stop it for good")?;
    app.wait_for("role:button[Stopping…]")?;

    // The run asks now: Stop is still on its way, and takes no second press.
    app.press("label:Change the runs")?;
    app.wait_for("text:Asks you a question")?;
    assert!(!app.screen().enabled("role:button[Stopping…]")?);
    assert!(!app.shows("Stop"));
    Ok(())
}
