//! The UI's root on nsh's headless engine: its window shows the frame, which waits for the stream of flow.

use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

#[test]
fn the_window_shows_the_frame_until_the_stream_answers() -> Result<(), String> {
    let config = EngineConfig::new(Root::of::<flow_ui::App>());
    let mut app = Headless::start(config).expect("the UI starts");

    app.wait_for("text:Connecting to flow…")?;
    app.wait_for("label:Find a run")?;
    app.wait_for("text:Open a run to see it here.")
}
