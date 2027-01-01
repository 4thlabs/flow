//! What the user is told of a story that does not read, on nsh's headless engine.

use flow_api::Theme;
use nsh_base::button;
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root_with};

use super::tell;
use crate::components::refusals;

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
