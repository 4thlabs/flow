//! The UI's root on nsh's headless engine: its window shows the frame, which waits for the stream of flow.

use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen, WAIT};

#[test]
fn the_window_shows_the_frame_until_the_stream_answers() -> Result<(), String> {
    let config = EngineConfig::new(Root::of::<flow_ui::App>());
    let mut app = Headless::start(config).expect("the UI starts");

    app.wait_for("text:Connecting to flow…")?;
    app.wait_for("label:Find a run")?;
    app.wait_for("text:Open a run to see it here.")
}

#[test]
fn the_text_is_drawn_in_overpass() -> Result<(), String> {
    let config = EngineConfig::new(Root::of::<flow_ui::App>());
    let mut app = Headless::start(config).expect("the UI starts");
    let in_overpass = |screen: &Screen| {
        let style = screen.span_style("text:Open a run to see it here.");

        style.is_ok_and(|style| {
            style
                .font_family
                .is_some_and(|family| &*family.name() == "Overpass")
        })
    };

    app.wait_until("the text in Overpass", WAIT, in_overpass)
}
