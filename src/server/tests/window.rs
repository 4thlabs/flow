//! The UI launched on a flow of the process of the test, as `flow window <settings>` launches it, on nsh's headless
//! engine: no window, no GTK. A process of its own, as the client that the UI is launched with is a static.

use std::net::TcpListener;

use flow_api::Runs as _;
use flow_server::{Flow, Settings};
use nsh_engine::geometry::{px, size};
use nsh_engine::{EngineConfig, Idiom, Os, Root};
use nsh_testing::Headless;
use tokio::runtime::Runtime;
use tokio::sync::watch;

use place::Place;

#[expect(
    dead_code,
    reason = "the window calls flow as the UI does, not its tools"
)]
mod place;

/// The settings of the place.
fn settings(place: &Place) -> Settings {
    Settings::read(&place.path("flow.toml")).expect("the settings of the place are right")
}

#[test]
fn the_window_shows_the_runs_of_its_flow_live_and_asks_no_token() -> Result<(), String> {
    let runtime = Runtime::new().expect("a tokio runtime starts");
    let place = Place::new();
    let flow = runtime
        .block_on(Flow::open(settings(&place)))
        .map_err(|error| error.to_string())?;
    let api = flow
        .local(runtime.handle().clone())
        .map_err(|error| error.to_string())?;
    let (stop, stopped) = watch::channel(false);
    let served = runtime.spawn(flow.serve(Some(stopped)));
    let said = |error: quoll::Error| error.to_string();

    // No run takes a place: a run stays in the queue, and no agent starts.
    runtime
        .block_on(async { api.runs().set_parallel(Some(0)).await })
        .map_err(said)?;
    flow_ui::launched_with(api.clone())?;

    let mut config = EngineConfig::new(Root::of::<flow_ui::App>());

    // A window of a desktop, as `flow window` opens on Linux, with room for every column: the headless engine is a
    // phone of iOS by default.
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = size(px(1440.0), px(960.0));

    let mut window = Headless::start(config).expect("the window starts");

    window.wait_for("label:Find a run")?;
    window.wait_for("text:Live")?;
    assert!(
        !window
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("Give the token")),
        "a launched window asks for no token"
    );

    let run = place.new_run(12);

    runtime
        .block_on(async { api.runs().start(run).await })
        .map_err(said)?;
    window.wait_for("label:flow-12, In the queue")?;
    runtime
        .block_on(async { api.runs().stop("flow-12".to_owned()).await })
        .map_err(said)?;
    window.wait_for("label:flow-12, Stopped")?;

    // The window closed, flow stops and lets another flow have its runs.
    stop.send_replace(true);
    runtime
        .block_on(served)
        .expect("it ends")
        .map_err(|error| error.to_string())?;
    runtime
        .block_on(Flow::open(settings(&place)))
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[test]
fn a_second_flow_on_the_same_runs_is_refused_before_it_listens() {
    let runtime = Runtime::new().expect("a tokio runtime starts");
    let place = Place::new();
    let _first = runtime
        .block_on(Flow::open(settings(&place)))
        .expect("the first flow has the runs");
    // An address that the second could not take: it says that the runs are taken, so it never tries it.
    let taken = TcpListener::bind("127.0.0.1:0").expect("an address");
    let mut second = settings(&place);

    second.listen = taken.local_addr().expect("its address");
    let refused = runtime
        .block_on(Flow::open(second))
        .expect_err("another flow has the runs");

    assert!(
        refused
            .to_string()
            .starts_with("another flow has the runs of"),
        "{refused}"
    );
}
