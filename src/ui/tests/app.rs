//! The UI's root on nsh's headless engine, launched with no client: it asks for the token of flow first, then calls
//! flow, which is nowhere here. `src/server/tests/page.rs` opens it on a flow.

use nsh_engine::geometry::{px, size};
use nsh_engine::{EngineConfig, Idiom, Os, Root};
use nsh_testing::{Headless, Screen, WAIT};

/// The UI, launched by no program, before it has a token.
fn start() -> Headless {
    let config = EngineConfig::new(Root::of::<flow_ui::App>());

    Headless::start(config).expect("the UI starts")
}

#[test]
fn a_ui_with_no_client_asks_for_the_token_first() -> Result<(), String> {
    let mut app = start();

    app.wait_for("label:The token")?;
    app.wait_for("text:Give the token")
}

#[test]
fn with_a_token_and_no_flow_to_call_the_frame_says_why() -> Result<(), String> {
    let mut app = start();

    app.wait_for("label:The token")?;
    app.type_text("label:The token", "atoken")?;
    app.press("text:Give the token")?;
    // Built without FLOW_URL, and with no page, the UI has no address to call.
    app.wait_for("text:Not live")?;
    app.wait_until("why it is not live", WAIT, |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.starts_with("no flow to call"))
    })?;
    app.wait_for("label:Find a run")?;
    app.wait_for("text:Open a run to see it here.")
}

#[test]
fn a_token_forgotten_in_the_settings_is_asked_for_again() -> Result<(), String> {
    let mut config = EngineConfig::new(Root::of::<flow_ui::App>());

    // A page of a browser on a desktop, wide enough for the side bar: the headless engine is a phone of iOS by default,
    // whose split view is the system's.
    config.environment.os = Os::Web;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = size(px(1440.0), px(960.0));

    let mut app = Headless::start(config).expect("the UI starts");

    app.wait_for("label:The token")?;
    app.type_text("label:The token", "atoken")?;
    app.press("text:Give the token")?;
    app.wait_for("role:tab[Settings]")?;
    app.press("role:tab[Settings]")?;
    // Before the stream is live, the count is not known.
    app.wait_for("text:Known once the stream is live.")?;
    app.press("text:Forget the token")?;
    app.wait_for("text:Give the token")?;

    assert!(!app.shows("Settings"));
    Ok(())
}

#[test]
fn the_text_is_drawn_in_overpass() -> Result<(), String> {
    let mut app = start();
    let in_overpass = |screen: &Screen| {
        let style = screen.span_style("text:the page sends it to flow, and keeps it.");

        style.is_ok_and(|style| {
            style
                .font_family
                .is_some_and(|family| &*family.name() == "Overpass")
        })
    };

    app.wait_until("the text in Overpass", WAIT, in_overpass)
}
