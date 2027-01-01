//! The questions of the open run, on made-up runs, on nsh's headless engine.

use flow_api::Status;
use nsh_testing::{Headless, Screen, WAIT};

use crate::scene::{SceneProps, question, run, shown, start};
use crate::store::Feed;

/// The width of a window with room for every column.
const WIDE: f32 = 1440.0;

/// The scene, with the run open that asks `questions`, its stream `feed`.
fn asks(questions: Vec<flow_api::Point>, feed: Feed) -> Headless {
    start(
        WIDE,
        SceneProps {
            detail: Some(shown(Status::Asking, questions)),
            feed,
            ..SceneProps::default()
        },
    )
}

/// Whether the button of the answer takes a press.
fn can_send(app: &Headless) -> Result<bool, String> {
    app.screen().enabled("role:button[Send the answer]")
}

/// Whether the option `name` is the one checked.
fn is_checked(screen: &Screen, name: &str) -> bool {
    screen
        .accessibility_state(&format!("role:radio[{name}]"))
        .is_ok_and(|state| state.checked == Some(nsh_core::Checked::True))
}

/// Opens another section, then the runs again.
fn elsewhere(app: &mut Headless) -> Result<(), String> {
    app.press("role:tab[Settings]")?;
    app.wait_for_gone("id:question", WAIT)?;
    app.press("role:tab[Runs]")?;
    app.wait_for("id:question")
}

#[test]
fn a_question_shows_in_full_with_its_options() -> Result<(), String> {
    let long = "Which of the three forms do we keep, as the guide and flow will copy the one picked, and every \
                page that shows it will read it whole, whatever the width of the window?";
    let mut app = asks(vec![question(long, &["a", "b", "c"])], Feed::Live);

    app.wait_for(&format!("text:{long}"))?;
    app.wait_for(&format!("text:Why it asks: {long}"))?;

    for option in ["a", "b", "c"] {
        app.wait_for(&format!("role:radio[{option}]"))?;
    }

    app.wait_for("label:Or in your own words")?;
    assert!(!can_send(&app)?, "nothing is chosen yet");

    // An option chosen is the answer: it fills nothing in.
    app.press("role:radio[b]")?;
    app.wait_until("b is checked", WAIT, |screen| is_checked(screen, "b"))?;

    let screen = app.screen();

    assert_eq!(screen.input_text("id:words-0")?, Some(""));
    assert!(can_send(&app)?);
    Ok(())
}

#[test]
fn several_questions_are_answered_together() -> Result<(), String> {
    let mut app = asks(
        vec![question("Which one?", &["a", "b"]), question("Why?", &[])],
        Feed::Live,
    );

    app.wait_for("text:Which one?")?;
    app.wait_for("text:Why?")?;
    // One button for both, and the second question has no options.
    assert_eq!(app.screen().count("role:button[Send the answer]")?, 1);
    assert_eq!(app.screen().count("id:question >> role:radio")?, 2);

    app.press("role:radio[a]")?;
    app.wait_for("role:radio[a]")?;
    assert!(!can_send(&app)?, "the second question has no answer");

    app.type_text("id:words-1", "Because.")?;
    app.wait_until("the button takes a press", WAIT, |screen| {
        screen
            .enabled("role:button[Send the answer]")
            .unwrap_or(false)
    })
}

#[test]
fn no_answer_is_sent_while_the_stream_is_lost() -> Result<(), String> {
    let mut app = asks(
        vec![question("Which one?", &["a", "b"])],
        Feed::Lost("a cut".to_owned()),
    );

    app.wait_for("text:Which one?")?;
    app.type_text("id:words-0", "c")?;
    app.wait_for("text:c")?;
    assert!(!can_send(&app)?);
    Ok(())
}

#[test]
fn a_call_that_fails_is_said_and_the_answer_stays() -> Result<(), String> {
    let mut app = asks(vec![question("Which one?", &["a", "b"])], Feed::Live);

    app.wait_for("text:Which one?")?;
    app.press("role:radio[a]")?;
    app.wait_until("the button takes a press", WAIT, |screen| {
        screen
            .enabled("role:button[Send the answer]")
            .unwrap_or(false)
    })?;
    // Nothing answers at the address of the scene's client.
    app.press("role:button[Send the answer]")?;
    app.wait_for("role:alert")?;
    app.wait_until("the button takes a press again", WAIT, |screen| {
        screen
            .enabled("role:button[Send the answer]")
            .unwrap_or(false)
    })?;

    app.press("text:Dismiss")?;
    app.wait_for_gone("role:alert", WAIT)
}

#[test]
fn an_answer_stays_while_another_section_is_open() -> Result<(), String> {
    let mut app = asks(
        vec![question("Which one?", &["a", "b"]), question("Why?", &[])],
        Feed::Live,
    );

    app.wait_for("text:Which one?")?;
    app.press("role:radio[a]")?;
    app.type_text("id:words-1", "Because.")?;
    elsewhere(&mut app)?;

    assert!(is_checked(app.screen(), "a"));
    assert_eq!(app.screen().input_text("id:words-1")?, Some("Because."));
    assert!(can_send(&app)?);

    // The call ends while the part is gone, as nothing answers: the answer can be sent again.
    app.press("role:button[Send the answer]")?;
    elsewhere(&mut app)?;
    app.wait_for("role:alert")?;
    app.wait_until("the button takes a press again", WAIT, |screen| {
        screen.enabled("role:button[Send the answer]") == Ok(true)
    })?;
    assert_eq!(app.screen().input_text("id:words-1")?, Some("Because."));
    Ok(())
}

#[test]
fn an_answer_stays_while_another_run_is_open() -> Result<(), String> {
    let detail = shown(
        Status::Asking,
        vec![question("Which one?", &["a", "b"]), question("Why?", &[])],
    );
    let other = run("flow-4", "#4", Status::Working);
    let mut app = start(
        WIDE,
        SceneProps {
            runs: vec![other.clone()],
            detail: Some(detail.clone()),
            feed: Feed::Live,
            then: vec![vec![detail.run, other]],
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Which one?")?;
    app.press("role:radio[a]")?;
    app.type_text("id:words-1", "Because.")?;
    app.press("label:flow-4, write, at work")?;
    app.wait_for_gone("id:question", WAIT)?;

    // Flow shows the run again once it is open again.
    app.press("label:flow-3, Asks you a question")?;
    app.press("label:Change the runs")?;
    app.wait_for("id:question")?;
    assert!(is_checked(app.screen(), "a"));
    assert_eq!(app.screen().input_text("id:words-1")?, Some("Because."));
    assert!(can_send(&app)?);
    Ok(())
}

#[test]
fn the_same_questions_asked_again_show_with_no_answer() -> Result<(), String> {
    let questions = vec![question("Which one?", &["a", "b"])];
    let mut again = shown(Status::Asking, questions.clone());

    again.run.since = "2026-12-24T10:00:00Z".to_owned();

    let mut app = start(
        WIDE,
        SceneProps {
            detail: Some(shown(Status::Asking, questions)),
            feed: Feed::Live,
            then: vec![vec![again.run]],
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Which one?")?;
    app.type_text("id:words-0", "c")?;
    app.press("label:Change the runs")?;
    app.wait_until("nothing typed", WAIT, |screen| {
        screen.input_text("id:words-0") == Ok(Some(""))
    })
}

#[test]
fn a_run_that_does_not_ask_shows_no_question() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            detail: Some(shown(
                Status::Working,
                vec![question("Which one?", &["a", "b"])],
            )),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:4thlabs/flow #3, workflow review")?;
    assert!(!app.shows("Which one?"));
    Ok(())
}

/// Opening a run reads it again, and the scene has no flow to read: what shows of it meanwhile is what the store kept.
#[test]
fn a_run_opened_again_shows_no_old_question() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            runs: vec![run("flow-4", "#4", Status::Working)],
            detail: Some(shown(
                Status::Asking,
                vec![question("Which one?", &["a", "b"])],
            )),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:Which one?")?;
    // A press on the run already open keeps what shows.
    app.press("label:flow-3, Asks you a question")?;
    assert!(app.shows("Which one?"));

    app.press("label:flow-4, write, at work")?;
    app.wait_for("text:4thlabs/flow #4, workflow review")?;
    app.press("label:flow-3, Asks you a question")?;
    app.wait_for("text:4thlabs/flow #3, workflow review")?;
    assert!(!app.shows("Which one?"));
    Ok(())
}
