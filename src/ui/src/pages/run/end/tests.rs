//! Stop and Clean of the open run, on made-up runs, on nsh's headless engine.

use flow_api::Status;
use nsh_testing::{DialogAnswer, Headless, WAIT};

use crate::scene::{SceneProps, run, shown, start};
use crate::store::Feed;

/// The width of the mock-up.
const WIDE: f32 = 1440.0;

/// The scene, with the run open that does `status`, in the worktree `/work/flow-3`, its stream `feed`. The test answers
/// its dialogs itself.
fn open(status: Status, feed: Feed) -> Headless {
    let mut detail = shown(status, Vec::new());

    detail.worktree = Some("/work/flow-3".to_owned());

    let mut app = start(
        WIDE,
        SceneProps {
            detail: Some(detail),
            feed,
            ..SceneProps::default()
        },
    );

    app.answer_dialogs_myself();
    app
}

/// The title and the description of the dialog shown.
fn asked(app: &Headless) -> Option<(String, String)> {
    let dialog = app.pending_dialog()?;

    Some((
        dialog.title.clone().unwrap_or_default(),
        dialog.message.clone().unwrap_or_default(),
    ))
}

#[test]
fn stop_asks_once_more_then_calls_flow() -> Result<(), String> {
    let mut app = open(Status::Working, Feed::Live);

    app.wait_for("role:button[Stop]")?;
    assert!(!app.shows("Clean"));

    app.press("role:button[Stop]")?;
    assert_eq!(
        asked(&app),
        Some((
            "Stop flow-3 for good?".to_owned(),
            "The run and its agents stop for good: it cannot go on. Its branch, its worktree and its pull request \
             stay."
                .to_owned()
        ))
    );

    // Kept, it calls nothing.
    app.answer_dialog(DialogAnswer::Press("Keep it going".to_owned()))?;
    assert!(!app.shows("Stopping…"));
    assert_eq!(app.screen().count("role:alert")?, 0);

    // Chosen, it calls flow, which nothing answers here: the refusal is a toast.
    app.press("role:button[Stop]")?;
    app.answer_dialog(DialogAnswer::Press("Stop it for good".to_owned()))?;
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
    let mut app = start(
        WIDE,
        SceneProps {
            detail: Some(shown(Status::Working, Vec::new())),
            feed: Feed::Live,
            cuts: true,
            ..SceneProps::default()
        },
    );

    app.answer_dialogs_myself();
    app.wait_for("role:button[Stop]")?;

    // Kept, there is nothing to say.
    app.press("role:button[Stop]")?;
    app.press("label:Change the stream")?;
    app.answer_dialog(DialogAnswer::Press("Keep it going".to_owned()))?;
    app.wait_for("role:button[Stop]")?;
    assert_eq!(app.screen().count("role:alert")?, 0);

    app.press("label:Change the stream")?;
    app.press("role:button[Stop]")?;
    app.press("label:Change the stream")?;
    app.answer_dialog(DialogAnswer::Press("Stop it for good".to_owned()))?;
    app.wait_for("text:Nothing was sent: the stream of flow is not live.")?;
    app.wait_for("role:button[Stop]")
}

#[test]
fn what_the_user_chooses_outlives_the_part_that_asked() -> Result<(), String> {
    let mut detail = shown(Status::Working, Vec::new());

    detail.worktree = Some("/work/flow-3".to_owned());

    let mut app = start(
        WIDE,
        SceneProps {
            runs: vec![run("flow-4", "#4", Status::Working)],
            detail: Some(detail),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.answer_dialogs_myself();
    app.wait_for("role:button[Stop]")?;
    app.press("role:button[Stop]")?;

    // Another run opens while the dialog waits: the part that asked is gone, and the call is still made.
    app.press("label:flow-4, write, at work")?;
    app.wait_for_gone("role:button[Stop]", WAIT)?;
    app.answer_dialog(DialogAnswer::Press("Stop it for good".to_owned()))?;
    app.wait_for("role:alert")
}

#[test]
fn clean_says_first_what_it_removes() -> Result<(), String> {
    let mut app = open(Status::Stopped, Feed::Live);

    app.wait_for("role:button[Clean]")?;
    assert!(!app.shows("Stop"));

    app.press("role:button[Clean]")?;

    let (title, removes) = asked(&app).ok_or("a dialog")?;

    assert_eq!(title, "Clean flow-3?");
    assert!(
        removes.contains("/work/flow-3, is removed if flow made it"),
        "{removes}"
    );
    assert!(removes.ends_with("its journal is kept."), "{removes}");

    app.answer_dialog(DialogAnswer::Press("Clean it".to_owned()))?;
    app.wait_for("role:alert")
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

#[test]
fn a_second_press_while_the_user_chooses_asks_nothing() -> Result<(), String> {
    let mut app = open(Status::Working, Feed::Live);

    app.wait_for("role:button[Stop]")?;
    app.press("role:button[Stop]")?;
    assert!(app.pending_dialog().is_some());

    // The first press is on its way from the press itself: a second one finds no button to take it.
    app.wait_until("Stop takes no press", WAIT, |screen| {
        screen.enabled("role:button[Stopping…]") == Ok(false)
    })?;
    assert!(app.press("role:button[Stopping…]").is_err());

    // Kept, the action takes a press again.
    app.answer_dialog(DialogAnswer::Press("Keep it going".to_owned()))?;
    app.wait_until("Stop takes a press", WAIT, |screen| {
        screen.enabled("role:button[Stop]") == Ok(true)
    })
}

#[test]
fn an_action_on_its_way_stays_so_while_the_run_changes() -> Result<(), String> {
    let mut detail = shown(Status::Working, Vec::new());
    let mut asking = detail.run.clone();

    detail.worktree = Some("/work/flow-3".to_owned());
    asking.status = Status::Asking;
    asking.since = "2026-12-23T10:09:05Z".to_owned();

    let mut app = start(
        WIDE,
        SceneProps {
            detail: Some(detail),
            feed: Feed::Live,
            then: vec![vec![asking]],
            ..SceneProps::default()
        },
    );

    app.answer_dialogs_myself();
    app.wait_for("role:button[Stop]")?;
    app.press("role:button[Stop]")?;
    app.wait_for("role:button[Stopping…]")?;

    // The run asks now: Stop is still on its way, and takes no second press.
    app.press("label:Change the runs")?;
    app.wait_for("text:Asks you a question")?;
    assert!(!app.screen().enabled("role:button[Stopping…]")?);
    assert!(!app.shows("Stop"));
    Ok(())
}
