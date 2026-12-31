//! The map of the open run, on nsh's headless engine.

use flow_api::{Run, Status, WorkflowDetail};
use nsh_core::prelude::*;
use nsh_testing::Headless;

use crate::scene::{SceneProps, row, run, start, workflow};
use crate::store::Feed;

/// The shell with `run`, opened, and `workflows`, in a window of `width` by `height`.
fn opened(
    run: Run,
    workflows: Vec<WorkflowDetail>,
    width: f32,
    height: f32,
) -> Result<Headless, String> {
    let label = format!("label:{}, {}, at work", run.name, run.state);
    let mut app = start(SceneProps {
        runs: vec![run],
        feed: Feed::Live,
        workflows,
        ..SceneProps::default()
    });

    app.set_viewport(size(px(width), px(height)))?;
    app.wait_for(&label)?;
    app.press(&label)?;
    app.wait_for("text:#2")?;
    Ok(app)
}

/// A run at work in the made-up workflow of ten states in a row.
fn in_a_row() -> Run {
    Run {
        workflow: "row".to_owned(),
        state: "step-1".to_owned(),
        ..run("flow-2", "#2", Status::Working)
    }
}

/// Whether the station `name` is within the width of the map's scroll, as far as it is on the screen.
fn in_view(app: &Headless, name: &str) -> Result<bool, String> {
    let screen = app.screen();
    let map = screen.layout("id:map")?.ok_or("no map")?.bounds;
    let station = screen
        .layout(&format!("id:map >> text:/^{name}$/"))?
        .ok_or("no station")?
        .bounds;

    Ok(station.left() >= map.left() && station.right() <= map.right())
}

/// Scrolls the map to its end, and says whether the station `name` was out of view before, and is in view after.
fn scrolled_into_view(app: &mut Headless, name: &str) -> Result<(), String> {
    assert!(!in_view(app, name)?, "{name} is in view before the scroll");
    app.scroll("id:map", px(5000.0))?;
    assert!(
        in_view(app, name)?,
        "{name} is not in view after the scroll"
    );
    Ok(())
}

#[test]
fn the_open_run_shows_the_map_of_its_workflow() -> Result<(), String> {
    let mut app = opened(
        run("flow-2", "#2", Status::Working),
        vec![row(3), workflow()],
        1440.0,
        1080.0,
    )?;

    app.wait_for("id:map")?;
    app.wait_for("text:merged")?;
    app.wait_for("text:advise")?;

    assert!(!app.shows("step-1"));
    Ok(())
}

#[test]
fn an_open_run_whose_workflow_is_not_known_shows_no_map() -> Result<(), String> {
    let app = opened(
        run("flow-2", "#2", Status::Working),
        Vec::new(),
        1440.0,
        1080.0,
    )?;

    assert_eq!(app.screen().count("id:map")?, 0);
    assert!(!app.shows("merged"));
    Ok(())
}

#[test]
fn on_a_phone_the_map_scrolls_sideways() -> Result<(), String> {
    let mut app = opened(
        run("flow-2", "#2", Status::Working),
        vec![workflow()],
        390.0,
        844.0,
    )?;

    app.wait_for("text:merged")?;

    let node = app
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some("map"))
        .ok_or("no map")?;
    let content = node
        .scroll
        .and_then(|scroll| scroll.content_size)
        .ok_or("no content size")?;

    assert!(node.bounds.size.width < content.width);
    scrolled_into_view(&mut app, "merged")
}

#[test]
fn a_row_of_ten_states_is_drawn_at_full_size_at_1280_and_scrolls() -> Result<(), String> {
    let mut app = opened(in_a_row(), vec![row(10)], 1280.0, 800.0)?;

    app.wait_for("text:step-10")?;

    for name in ["step-1", "step-10"] {
        assert_eq!(
            app.screen()
                .span_style(&format!("id:map >> text:/^{name}$/"))?
                .font_size,
            px(17.0)
        );
    }

    scrolled_into_view(&mut app, "step-10")
}
