//! The map of a workflow alone, with no run, on nsh's headless engine.

use flow_api::WorkflowDetail;
use flow_map::{Size, lay_out};
use nsh_core::prelude::*;
use nsh_testing::Headless;

use crate::scene::{SceneProps, start, workflow};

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
fn the_map_alone_shows_each_station_and_each_stop() -> Result<(), String> {
    let mut app = alone(workflow());

    for name in STATES.iter().chain(&STOPS) {
        app.wait_for(&format!("text:{name}"))?;
    }

    Ok(())
}

#[test]
fn each_station_holds_its_name_on_one_line() -> Result<(), String> {
    let mut app = alone(workflow());

    app.wait_for("text:merged")?;

    let screen = app.screen();
    let nodes = screen.layout_nodes();

    for name in STATES {
        let id = screen.id(&format!("text:{name}"))?;
        let text = nodes.iter().find(|node| node.id == id).ok_or("no text")?;
        let station = nodes
            .iter()
            .find(|node| node.id == text.parent)
            .ok_or("no station")?;
        let (inner, outer) = (text.bounds, station.bounds);

        assert!(
            inner.left() >= outer.left()
                && inner.right() <= outer.right()
                && inner.top() >= outer.top()
                && inner.bottom() <= outer.bottom(),
            "{name}: {inner:?} is not inside {outer:?}"
        );
        assert!(inner.size.height < px(34.0), "{name} takes two lines");
    }

    Ok(())
}

#[test]
fn the_map_says_its_words_to_a_screen_reader() -> Result<(), String> {
    let words = lay_out(&workflow(), |_, _| Size {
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
