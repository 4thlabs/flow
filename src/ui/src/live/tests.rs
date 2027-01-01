//! What the user is told of a story that does not read, and the count of the runs at once between the presses of the
//! user and the reads of the stream, on nsh's headless engine.

use flow_api::Theme;
use nsh_base::button;
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, WAIT, windowed_root_with};

use super::{follow, tell};
use crate::components::refusals;
use crate::scene::{Places, SceneProps, start};
use crate::store;

/// A button for each end of a read of the story of `flow-3`, and the toasts: a press ends one, as the stream would.
#[component]
fn Reads() -> impl IntoElement {
    provide_context(Theme::default());

    let read = |label: &'static str, ends: fn() -> Result<(), quoll::Error>| {
        button()
            .accessibility_label(label)
            .on_press(move |_: &()| tell("flow-3", ends()))
            .child(text(label))
    };

    view()
        .flex_1()
        .child(read("Fail", || Err(quoll::Error::internal("no journal"))))
        .child(read("Read", || Ok(())))
        .child(refusals())
}

#[test]
fn a_story_that_does_not_read_is_said_once_until_it_reads() -> Result<(), String> {
    let root = windowed_root_with::<Reads>(Default::default);
    let mut app = Headless::start(EngineConfig::new(root)).expect("the scene starts");
    let toasts = |app: &Headless| app.screen().count("role:alert");

    app.wait_for("role:button[Fail]")?;
    app.press("role:button[Fail]")?;
    app.wait_for("role:alert")?;

    // The run changes twice more, and its story still does not read.
    app.press("role:button[Fail]")?;
    app.press("role:button[Fail]")?;
    assert_eq!(toasts(&app)?, 1);

    // Once it has read, a new failure is said.
    app.press("role:button[Read]")?;
    app.press("role:button[Fail]")?;
    assert_eq!(toasts(&app)?, 2);
    Ok(())
}

const MORE: &str = "role:button[One more run at once]";

/// The change that flow tells of its places, and one of a newer flow, which makes the UI read everything.
const PLACES: &str = r#"{"kind":"parallel"}"#;
const UNKNOWN: &str = r#"{"kind":"newer"}"#;

/// The settings on the stream of a made-up flow, which said `count` runs at once: no call is on its way.
fn settings(count: u32) -> Result<(Headless, Places), String> {
    let flow = Places::default();
    let mut app = start(
        1_440.0,
        SceneProps {
            follows: Some(flow.clone()),
            ..SceneProps::default()
        },
    );

    read(&flow, count)?;
    app.wait_for("text:Live")?;
    app.press("role:tab[Settings]")?;
    shows(&mut app, count)?;
    Ok((app, flow))
}

/// Waits for a read of the places, and answers it with `count`.
fn read(flow: &Places, count: u32) -> Result<(), String> {
    flow.wait_read()?;
    flow.answer_read(count);
    Ok(())
}

/// Waits for the settings to show `count`.
fn shows(app: &mut Headless, count: u32) -> Result<(), String> {
    app.wait_until(&format!("{count} runs at once"), WAIT, |screen| {
        screen.match_texts("id:count") == Ok(vec![count.to_string()])
    })
}

/// Presses `+`, once it takes a press, and waits for the call that it makes: `calls` are then all those made.
fn press(app: &mut Headless, flow: &Places, calls: &[&str]) -> Result<(), String> {
    app.wait_until("`+` takes a press", WAIT, |screen| {
        screen.enabled(MORE) == Ok(true)
    })?;
    app.press(MORE)?;
    assert_eq!(flow.wait_change()?, calls);
    Ok(())
}

/// Gives the read held, which began before the last press, the old count `old`, and waits until the UI has taken it:
/// the change told after it is read only then.
fn crossed(flow: &Places, old: u32) -> Result<(), String> {
    flow.tell(PLACES);
    read(flow, old)?;
    flow.wait_read()
}

/// The change of the first press is told on the stream, and read before the second press.
#[test]
fn a_press_starts_from_the_answer_to_the_last_one_whatever_was_read_before_it() -> Result<(), String>
{
    let (mut app, flow) = settings(5)?;

    press(&mut app, &flow, &["6"])?;
    flow.answer_change(Some(6));
    shows(&mut app, 6)?;
    flow.tell(PLACES);
    flow.wait_read()?;

    press(&mut app, &flow, &["6", "7"])?;
    crossed(&flow, 6)?;
    flow.answer_change(Some(7));
    shows(&mut app, 7)?;

    press(&mut app, &flow, &["6", "7", "8"])
}

#[test]
fn a_count_that_another_client_sets_back_during_a_press_is_the_one_that_stays() -> Result<(), String>
{
    let (mut app, flow) = settings(4)?;

    press(&mut app, &flow, &["5"])?;
    flow.tell(PLACES);
    crossed(&flow, 4)?;

    // flow took the 5, then the 4 of the other client: the answer to the press comes last.
    flow.answer_change(Some(5));
    shows(&mut app, 5)?;
    read(&flow, 4)?;
    read(&flow, 4)?;
    shows(&mut app, 4)
}

/// Whether the places alone were read meanwhile, or everything.
#[test]
fn a_press_that_flow_refuses_leaves_the_count_that_flow_has() -> Result<(), String> {
    for change in [PLACES, UNKNOWN] {
        let (mut app, flow) = settings(4)?;

        press(&mut app, &flow, &["5"])?;
        flow.tell(change);
        crossed(&flow, 7)?;
        // What the engine did with the read is on the screen.
        assert!(app.settle());
        assert_eq!(
            app.screen().match_texts("id:count")?,
            ["4"],
            "{change}: read during the press"
        );

        // The read that began during the press brings nothing either.
        flow.answer_change(None);
        app.wait_for("role:alert")?;
        flow.answer_read(7);
        read(&flow, 7)?;
        shows(&mut app, 7)?;
    }

    Ok(())
}

/// The settings closed during a press, then open again, know that it is on its way.
#[test]
fn the_settings_open_again_take_no_press_until_the_last_one_is_answered() -> Result<(), String> {
    let (mut app, flow) = settings(4)?;

    press(&mut app, &flow, &["5"])?;
    app.press("role:tab[Runs]")?;
    app.wait_for("label:Find a run")?;
    app.press("role:tab[Settings]")?;
    shows(&mut app, 4)?;
    assert!(!app.screen().enabled(MORE)?);

    flow.answer_change(Some(5));
    shows(&mut app, 5)?;
    press(&mut app, &flow, &["5", "6"])
}

/// A shell that waits for a change of the places, then the one that follows it, as when flow refuses the token.
#[component]
fn Again() -> impl IntoElement {
    store::start_change();
    follow(Places::default().client());

    text(|| match store::changes() {
        Some(_) => "no change is on its way",
        None => "a change is on its way",
    })
}

#[test]
fn a_shell_does_not_wait_for_the_change_of_the_one_before_it() -> Result<(), String> {
    let root = windowed_root_with::<Again>(Default::default);
    let mut app = Headless::start(EngineConfig::new(root)).expect("the scene starts");

    app.wait_for("text:no change is on its way")
}
