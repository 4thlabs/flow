//! The UI launched on a flow that runs elsewhere, as `flow window --server` launches it, on nsh's headless engine. A
//! process of its own, as the client that the UI is launched with is a static.

use std::fs;
use std::net::TcpListener;

use flow_api::Api;
use nsh_engine::geometry::{px, size};
use nsh_engine::{EngineConfig, Idiom, Os, Root};
use nsh_testing::{Headless, WAIT};
use quoll::client;
use tokio::runtime::Runtime;

use place::Place;

#[expect(
    dead_code,
    reason = "the window calls flow as the UI does, not its tools"
)]
mod place;

#[test]
fn a_window_on_a_flow_that_is_not_there_says_so_and_goes_live_once_it_is() -> Result<(), String> {
    let runtime = Runtime::new().expect("a tokio runtime starts");
    let place = Place::new();
    // A free port, which the flow takes once the window has said that it does not answer.
    let address = TcpListener::bind("127.0.0.1:0")
        .and_then(|free| free.local_addr())
        .expect("a free port");
    let api = client::builder()
        .with(client::bearer(&place.token))
        .build::<Api>(&format!("http://{address}"))
        .map_err(|error| error.to_string())?;

    flow_ui::launched_with(api)?;

    let mut config = EngineConfig::new(Root::of::<flow_ui::App>());

    // A window of a desktop, as `flow window` opens on Linux, wide enough for the side bar: the headless engine is a
    // phone of iOS by default, whose split view is the system's.
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = size(px(1440.0), px(960.0));

    let mut window = Headless::start(config).expect("the window starts");

    window.wait_for("text:Not live")?;

    // What the user does meanwhile stays once flow answers.
    window.press("role:button[New run]")?;
    window.wait_for("id:start")?;
    window.type_text("label:Issue or short name", "#77")?;

    let settings = fs::read_to_string(place.path("flow.toml")).expect("the settings");

    fs::write(
        place.path("flow.toml"),
        settings.replace(
            "listen    = '127.0.0.1:0'",
            &format!("listen    = '{address}'"),
        ),
    )
    .expect("it writes");

    let _flow = runtime.block_on(place.serve());

    window.wait_until("the window is live", WAIT, |screen| {
        !screen
            .texts()
            .iter()
            .any(|text| text.starts_with("Not live") || text.starts_with("Connecting"))
    })?;
    assert_eq!(
        window.screen().input_text("label:Issue or short name")?,
        Some("#77")
    );
    window.press("role:tab[Runs]")?;
    window.wait_for("label:Find a run")?;

    // A launched window has its token: it never asks for one.
    assert!(
        !window
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("Give the token"))
    );

    // Nor has it a token of its own to forget.
    window.press("role:tab[Settings]")?;
    window.wait_for("role:button[One more run at once]")?;

    assert!(!window.shows("The token"));
    assert!(!window.shows("Forget the token"));
    Ok(())
}
