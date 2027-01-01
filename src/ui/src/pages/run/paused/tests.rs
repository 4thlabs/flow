//! Why the open run is paused, on made-up runs, on nsh's headless engine.

use flow_api::Status;
use nsh_testing::{Headless, WAIT};

use crate::scene::{SceneProps, question, run, shown, start};
use crate::store::Feed;

/// The width of a window with room for every column.
const WIDE: f32 = 1440.0;

/// Why the run of the scene is paused: longer than a line, to be shown whole.
const WHY: &str = "the agent of write did not start: its prompt has 151243 bytes, over the 122880 allowed, and \
                   nothing of it was cut";

/// The scene, with the run open that is paused for `WHY`, its stream `feed`.
fn paused(feed: Feed) -> Headless {
    let status = Status::Paused {
        why: WHY.to_owned(),
    };

    start(
        WIDE,
        SceneProps {
            detail: Some(shown(status, Vec::new())),
            feed,
            ..SceneProps::default()
        },
    )
}

/// Whether the button that `name` says takes a press.
fn enabled(app: &Headless, name: &str) -> bool {
    app.screen()
        .enabled(&format!("role:button[{name}]"))
        .unwrap_or(false)
}

/// Opens another section, then the runs again.
fn elsewhere(app: &mut Headless) -> Result<(), String> {
    app.press("role:tab[Settings]")?;
    app.wait_for_gone("id:paused", WAIT)?;
    app.press("role:tab[Runs]")?;
    app.wait_for("id:paused")
}

#[test]
fn a_pause_says_why_in_full_and_restarts_its_task() -> Result<(), String> {
    let mut app = paused(Feed::Live);

    app.wait_for("text:Paused")?;
    app.wait_for(&format!("text:{WHY}"))?;
    assert!(enabled(&app, "Restart its task"));

    // Nothing answers at the address of the scene's caller: the refusal is a toast, and the button takes a press again.
    app.press("role:button[Restart its task]")?;
    app.wait_for("role:alert")?;
    app.wait_until("the button takes a press again", WAIT, |screen| {
        screen
            .enabled("role:button[Restart its task]")
            .unwrap_or(false)
    })
}

#[test]
fn words_go_to_its_agent_once_typed() -> Result<(), String> {
    let mut app = paused(Feed::Live);

    app.wait_for("label:Words for its agent")?;
    assert!(!enabled(&app, "Send to its agent"), "nothing is typed");

    app.type_text("id:words", "  ")?;
    app.wait_for("label:Words for its agent")?;
    assert!(!enabled(&app, "Send to its agent"), "blanks are no words");

    app.type_text("id:words", "Cut the prompt.")?;
    app.wait_until("the button takes a press", WAIT, |screen| {
        screen
            .enabled("role:button[Send to its agent]")
            .unwrap_or(false)
    })?;
    app.press("role:button[Send to its agent]")?;
    app.wait_for("role:alert")
}

#[test]
fn nothing_is_pressed_while_the_stream_is_lost() -> Result<(), String> {
    let mut app = paused(Feed::Lost("a cut".to_owned()));

    app.wait_for(&format!("text:{WHY}"))?;
    app.type_text("id:words", "Cut the prompt.")?;
    app.wait_for("text:Cut the prompt.")?;
    assert!(!enabled(&app, "Restart its task"));
    assert!(!enabled(&app, "Send to its agent"));
    Ok(())
}

#[test]
fn a_run_that_is_not_paused_shows_no_pause() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            detail: Some(shown(Status::Working, Vec::new())),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:4thlabs/flow #3, workflow review")?;
    assert!(!app.shows("Paused"));
    assert!(!app.shows("Restart its task"));
    Ok(())
}

#[test]
fn the_words_typed_stay_while_another_section_is_open() -> Result<(), String> {
    let mut app = paused(Feed::Live);

    app.wait_for("id:words")?;
    app.type_text("id:words", "Cut the prompt.")?;
    elsewhere(&mut app)?;
    assert_eq!(
        app.screen().input_text("id:words")?,
        Some("Cut the prompt.")
    );

    // The call ends while the part is gone, as nothing answers: the words can be sent again.
    app.press("role:button[Send to its agent]")?;
    elsewhere(&mut app)?;
    app.wait_for("role:alert")?;
    app.wait_until("the button takes a press again", WAIT, |screen| {
        screen.enabled("role:button[Send to its agent]") == Ok(true)
    })?;
    assert_eq!(
        app.screen().input_text("id:words")?,
        Some("Cut the prompt.")
    );
    Ok(())
}

#[test]
fn the_words_typed_stay_while_another_run_is_open() -> Result<(), String> {
    let why = WHY.to_owned();
    let detail = shown(Status::Paused { why }, Vec::new());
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

    app.wait_for("id:words")?;
    app.type_text("id:words", "Cut the prompt.")?;
    app.press("label:flow-4, write, at work")?;
    app.wait_for_gone("id:paused", WAIT)?;

    // Flow shows the run again once it is open again.
    app.press(&format!("label:flow-3, Paused: {WHY}"))?;
    app.press("label:Change the runs")?;
    app.wait_for("id:paused")?;
    assert_eq!(
        app.screen().input_text("id:words")?,
        Some("Cut the prompt.")
    );
    Ok(())
}

/// The scene, with the run open that asks a question or is paused, as `status`, then as each of `then`, one at each
/// press on `Change the runs`.
fn then(status: Status, then: Vec<Status>) -> Headless {
    let question = vec![question("Which one?", &[])];

    start(
        WIDE,
        SceneProps {
            detail: Some(shown(status, question.clone())),
            feed: Feed::Live,
            then: then
                .into_iter()
                .map(|status| vec![shown(status, question.clone()).run])
                .collect(),
            ..SceneProps::default()
        },
    )
}

/// A pause for `why`.
fn because(why: &str) -> Status {
    Status::Paused {
        why: why.to_owned(),
    }
}

/// Types `words` as the answer, and sends it: nothing answers at the address of the scene, so the call fails.
fn answer_in_vain(app: &mut Headless, words: &str) -> Result<(), String> {
    app.clear("id:words-0")?;
    app.type_text("id:words-0", words)?;
    app.press("role:button[Send the answer]")?;
    app.wait_for("role:alert")?;
    app.press("text:Dismiss")?;
    app.wait_for_gone("role:alert", WAIT)
}

#[test]
fn another_pause_shows_the_words_that_were_not_sent() -> Result<(), String> {
    let mut app = then(because(WHY), vec![because("its agent was cut")]);

    app.wait_for("id:words")?;
    app.type_text("id:words", "Cut the prompt.")?;
    app.press("label:Change the runs")?;
    app.wait_for("text:its agent was cut")?;
    assert_eq!(
        app.screen().input_text("id:words")?,
        Some("Cut the prompt.")
    );
    Ok(())
}

#[test]
fn a_pause_shows_the_last_answer_that_flow_did_not_take() -> Result<(), String> {
    let mut app = then(Status::Asking, vec![because(WHY)]);

    app.wait_for("id:words-0")?;
    answer_in_vain(&mut app, "The first one.")?;
    answer_in_vain(&mut app, "The second one.")?;
    app.press("label:Change the runs")?;
    app.wait_for("id:paused")?;
    assert_eq!(
        app.screen().input_text("id:words")?,
        Some("The second one.")
    );
    assert!(enabled(&app, "Send to its agent"));
    Ok(())
}

#[test]
fn an_answer_that_fails_takes_no_place_of_the_words_typed() -> Result<(), String> {
    let mut app = then(because(WHY), vec![Status::Asking, because(WHY)]);

    app.wait_for("id:words")?;
    app.type_text("id:words", "Cut the prompt.")?;
    // Sent in vain from the pause, they are still the user's.
    app.press("role:button[Send to its agent]")?;
    app.wait_for("role:alert")?;
    app.press("text:Dismiss")?;
    app.wait_for_gone("role:alert", WAIT)?;
    app.press("label:Change the runs")?;
    app.wait_for("id:words-0")?;
    answer_in_vain(&mut app, "The first one.")?;
    app.press("label:Change the runs")?;
    app.wait_for("id:paused")?;
    assert_eq!(
        app.screen().input_text("id:words")?,
        Some("Cut the prompt.")
    );
    Ok(())
}
