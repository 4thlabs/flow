//! The map of a workflow alone, with no run, on nsh's headless engine.

use flow_api::WorkflowDetail;
use flow_map::lay_out;
use nsh_core::prelude::*;
use nsh_core::{ApproxPrepared, ApproxTextEngine, AttributedText, TextEngine, TextLayout};
use nsh_testing::{Headless, Screen, WAIT};

use crate::scene::{SceneProps, config, start, workflow};

/// The states of the made-up workflow, then the tasks that its station `write` asks.
const STATES: [&str; 5] = ["plan", "write", "check", "wait", "merged"];
const STOPS: [&str; 3] = ["design", "search", "advise"];

/// The map of `workflow` alone, in place of the shell.
fn alone(workflow: WorkflowDetail) -> Headless {
    start(SceneProps {
        alone: Some(workflow),
        ..SceneProps::default()
    })
}

#[test]
fn the_map_alone_shows_each_station_and_each_stop_and_no_train() -> Result<(), String> {
    let mut app = alone(workflow());

    for name in STATES.iter().chain(&STOPS) {
        app.wait_for(&format!("text:{name}"))?;
    }

    assert_eq!(app.screen().count("id:train")?, 0);
    Ok(())
}

/// The box of the station `name`, once it is checked to hold its name on one line.
fn station(screen: &Screen, name: &str) -> Result<Bounds<Points>, String> {
    let nodes = screen.layout_nodes();
    let id = screen.id(&format!("text:{name}"))?;
    let text = nodes.iter().find(|node| node.id == id).ok_or("no text")?;
    let station = nodes
        .iter()
        .find(|node| node.id == text.parent)
        .ok_or("no station")?;
    let (inner, outer) = (text.bounds, station.bounds);

    if !(inner.left() >= outer.left()
        && inner.right() <= outer.right()
        && inner.top() >= outer.top()
        && inner.bottom() <= outer.bottom())
    {
        return Err(format!("{name}: {inner:?} is not inside {outer:?}"));
    }

    if inner.size.height >= px(34.0) {
        return Err(format!("{name} takes two lines"));
    }

    Ok(outer)
}

#[test]
fn each_station_holds_its_name_on_one_line() -> Result<(), String> {
    let mut app = alone(workflow());

    app.wait_for("text:merged")?;

    for name in STATES {
        station(app.screen(), name)?;
    }

    Ok(())
}

/// The text engine of the headless tests, which measures every family alike, made a tenth wider in Overpass, the font
/// of the UI: what a platform's engine does, as each font has its own widths.
struct WiderInOverpass;

impl TextEngine for WiderInOverpass {
    /// The text prepared by the headless engine, and how much wider it is.
    type Prepared = (ApproxPrepared, f32);

    fn prepare(&self, text: &AttributedText) -> Self::Prepared {
        let in_overpass = text.spans.iter().any(|span| {
            span.style
                .font_family
                .as_ref()
                .is_some_and(|family| &*family.name() == "Overpass")
        });

        (
            ApproxTextEngine.prepare(text),
            if in_overpass { 1.1 } else { 1.0 },
        )
    }

    fn measure(
        &self,
        (prepared, wider): &Self::Prepared,
        max_width: Option<Points>,
    ) -> Size<Points> {
        let measured = ApproxTextEngine.measure(prepared, max_width.map(|width| width / *wider));

        size(measured.width * *wider, measured.height)
    }

    fn layout(&self, (prepared, _): &Self::Prepared, size: Size<Points>) -> TextLayout {
        ApproxTextEngine.layout(prepared, size)
    }

    fn register_font(&self, data: &[u8]) -> Result<(), String> {
        ApproxTextEngine.register_font(data)
    }
}

#[test]
fn the_map_is_measured_again_in_the_fonts_of_the_ui() -> Result<(), String> {
    let config = config(SceneProps {
        alone: Some(workflow()),
        fonts: true,
        ..SceneProps::default()
    });
    let mut app =
        Headless::start_with_text_engine(config, || WiderInOverpass).expect("the scene starts");

    app.wait_for("text:merged")?;

    let before = station(app.screen(), "merged")?;

    app.press("label:Register the fonts")?;
    app.wait_until("the station measured in Overpass", WAIT, |screen| {
        station(screen, "merged").is_ok_and(|after| after.size.width > before.size.width)
    })?;

    for name in STATES {
        station(app.screen(), name)?;
    }

    Ok(())
}

#[test]
fn the_map_says_its_words_to_a_screen_reader() -> Result<(), String> {
    let words = lay_out(&workflow(), |_, _| flow_map::Size {
        width: 80.0,
        height: 38.0,
    })
    .expect("the made-up workflow is laid out")
    .words;
    let mut app = alone(workflow());

    app.wait_for(&format!("label:{words}"))?;

    assert!(
        words.starts_with("The workflow review as a line of stations: plan, write, check, merged.")
    );
    assert!(words.ends_with("write asks design, search and advise."));
    Ok(())
}

#[test]
fn a_workflow_that_cannot_be_laid_out_says_why() -> Result<(), String> {
    let mut wrong = workflow();

    wrong.first = "nowhere".to_owned();

    let mut app = alone(wrong);

    app.wait_for("text:the workflow cannot be laid out: the first state `nowhere` is no state")?;

    assert_eq!(app.screen().count("id:map")?, 0);
    Ok(())
}
