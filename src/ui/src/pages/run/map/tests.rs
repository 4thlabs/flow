//! The map of the open run, on nsh's headless engine.

use std::sync::{Arc, Mutex};

use flow_api::{Colour, Run, Status, Theme, WorkflowDetail};
use nsh_core::prelude::*;
use nsh_core::{MountItem, NodeId};
use nsh_testing::Headless;

use crate::runs::doing;
use crate::scene::{SceneProps, packed, row, run, start, workflow};
use crate::store::Feed;

/// The shell with `run`, opened, and `workflows`, in a window of `width` by `height`.
fn opened(
    run: Run,
    workflows: Vec<WorkflowDetail>,
    width: f32,
    height: f32,
) -> Result<Headless, String> {
    opened_with(
        SceneProps {
            runs: vec![run],
            feed: Feed::Live,
            workflows,
            ..SceneProps::default()
        },
        width,
        height,
    )
}

/// The shell with `props`, whose first run is opened, in a window of `width` by `height`.
fn opened_with(props: SceneProps, width: f32, height: f32) -> Result<Headless, String> {
    let run = props.runs.first().ok_or("no run")?;
    let label = format!("label:{}, {}", run.name, doing(run));
    let mut app = start(width, props);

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
    assert_eq!(drawn(&app)?.left(), node.bounds.left(), "cut on its left");
    scrolled_into_view(&mut app, "merged")
}

#[test]
fn on_a_compact_window_the_way_back_then_the_heading_then_the_map_show_within_its_column()
-> Result<(), String> {
    let app = opened(in_a_row(), vec![row(10)], 480.0, 960.0)?;
    let bounds = |selector: &str| -> Result<Bounds<Points>, String> {
        Ok(app
            .screen()
            .layout(selector)?
            .ok_or(format!("no {selector}"))?
            .bounds)
    };
    let (back, heading, map) = (
        bounds("role:button[Runs]")?,
        bounds("text:#2")?,
        bounds("id:map")?,
    );

    assert!(back.bottom() <= heading.top(), "{back:?} {heading:?}");
    assert!(heading.bottom() <= map.top(), "{heading:?} {map:?}");
    // The row of ten states is wider than the window: the map scrolls within the column.
    assert!(map.right() <= px(480.0), "{map:?}");
    assert!(drawn(&app)?.size.width > map.size.width);
    Ok(())
}

/// Where the map is drawn, in the window.
fn drawn(app: &Headless) -> Result<Bounds<Points>, String> {
    Ok(app.screen().layout("id:drawn")?.ok_or("no drawing")?.bounds)
}

#[test]
fn a_map_narrower_than_its_view_is_in_its_middle() -> Result<(), String> {
    let mut app = opened(
        run("flow-2", "#2", Status::Working),
        vec![workflow()],
        1440.0,
        1080.0,
    )?;

    app.wait_for("text:merged")?;

    let nodes = app.screen().layout_nodes();
    let map = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("map"))
        .ok_or("no map")?;
    let place = nodes
        .iter()
        .find(|node| node.id == map.parent)
        .ok_or("no place")?
        .bounds;
    let map = map.bounds;

    assert!(map.size.width < place.size.width);
    assert!(
        (map.left() - place.left() - (place.right() - map.right()))
            .0
            .abs()
            <= 1.0,
        "{map:?} in {place:?}"
    );
    Ok(())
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
            px(16.0)
        );
    }

    scrolled_into_view(&mut app, "step-10")
}

/// The made-up run `flow-2`, at `state`, doing `status`, its agent having asked `search`.
fn at(state: &str, status: Status) -> Run {
    Run {
        state: state.to_owned(),
        asked: Some("search".to_owned()),
        ..run("flow-2", "#2", status)
    }
}

/// The view of the station `name`, which holds its text.
fn station(app: &Headless, name: &str) -> Result<String, String> {
    let screen = app.screen();
    let text = screen.id(&format!("id:map >> text:/^{name}$/"))?;
    let nodes = screen.layout_nodes();
    let text = nodes.iter().find(|node| node.id == text).ok_or("no text")?;

    Ok(format!("view:{}", text.parent))
}

/// Whether the train is around the station `name`, as far as the halo reaches.
fn train_at(app: &Headless, name: &str) -> Result<bool, String> {
    let screen = app.screen();
    let train = screen.layout("id:train")?.ok_or("no train")?.bounds;
    let station = screen
        .layout(&station(app, name)?)?
        .ok_or("no station")?
        .bounds;

    Ok(train.origin.x == station.origin.x - px(8.0)
        && train.origin.y == station.origin.y - px(8.0)
        && train.size.width == station.size.width + px(16.0)
        && train.size.height == station.size.height + px(16.0))
}

/// The ground of the view `selector`, `0xRRGGBBAA`.
fn ground(app: &Headless, selector: &str) -> Result<u32, String> {
    let style = app.screen().view_style(selector)?.ok_or("no view")?;

    style
        .background_color
        .ok_or_else(|| format!("{selector} has no ground"))
}

#[test]
fn the_train_is_around_the_station_of_the_run_in_the_tone_of_what_it_does() -> Result<(), String> {
    let theme = Theme::default();
    let paused = Status::Paused {
        why: "a limit of the API".to_owned(),
    };
    let tones: [(Status, Colour); 4] = [
        (Status::Working, theme.working),
        (Status::Asking, theme.attention),
        (paused, theme.attention),
        (Status::Ended, theme.quiet),
    ];

    for (status, tone) in tones {
        let app = opened(
            at("check", status.clone()),
            vec![workflow()],
            1440.0,
            1080.0,
        )?;
        let halo = ground(&app, "id:train")?;

        assert!(train_at(&app, "check")?, "{status:?}");
        assert_eq!(
            ground(&app, &station(&app, "check")?)?,
            packed(tone),
            "{status:?}"
        );
        assert_eq!(
            ground(&app, &station(&app, "plan")?)?,
            packed(theme.text),
            "{status:?}"
        );
        assert_eq!(halo >> 8, packed(tone) >> 8, "{status:?}");
        assert!(halo & 0xff < 0xff, "{status:?}: the halo is opaque");
        assert_eq!(
            app.screen().count("id:ring")?,
            usize::from(status == Status::Working),
            "{status:?}"
        );

        if status == Status::Working {
            assert_eq!(ground(&app, "id:ring")? >> 8, packed(theme.working) >> 8);
        }
    }

    Ok(())
}

/// The frames that a test keeps: each view moved, and how long the layout animation that moves it lasts, if one does.
type Frames = Arc<Mutex<Vec<(NodeId, Option<f32>)>>>;

/// Each frame that `app` sends from now on: the view it moves, and how long the layout animation that moves it lasts,
/// in milliseconds, if one does. The headless screen puts each frame where it goes at once.
fn frames(app: &mut Headless) -> Frames {
    let frames = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&frames);

    app.observe(move |_, batch| {
        let mut animation = None;
        let mut kept = keep.lock().expect("no test panics with it");

        for item in &batch.items {
            match item {
                MountItem::LayoutAnimation(next) => {
                    animation = next.update.map(|update| update.duration_ms);
                }
                MountItem::Frame { id, .. } => kept.push((*id, animation)),
                _ => {}
            }
        }
    });
    frames
}

/// The run at work on `write`, opened, its button `Change the runs` pressed, which sends it to `check`, and the frames
/// from before the press.
fn about_to_go_on(reduce_motion: bool) -> Result<(Headless, Frames), String> {
    let mut app = opened_with(
        SceneProps {
            runs: vec![at("write", Status::Working)],
            then: vec![vec![at("check", Status::Working)]],
            feed: Feed::Live,
            workflows: vec![workflow()],
            ..SceneProps::default()
        },
        1440.0,
        1080.0,
    )?;

    app.set_environment("reduce motion", |env| env.reduce_motion = reduce_motion)?;
    assert!(train_at(&app, "write")?);

    let frames = frames(&mut app);

    app.press("label:Change the runs")?;
    Ok((app, frames))
}

#[test]
fn the_train_slides_to_the_next_state() -> Result<(), String> {
    let (mut app, frames) = about_to_go_on(false)?;

    app.wait_for("label:/flow-2 is at check, at work\\.$/")?;

    let train = app.screen().id("id:train")?;

    assert!(train_at(&app, "check")?);
    assert!(
        frames
            .lock()
            .expect("no test panics with it")
            .contains(&(train, Some(800.0)))
    );
    Ok(())
}

#[test]
fn with_less_motion_the_train_is_at_the_next_state_at_once_and_does_not_ring() -> Result<(), String>
{
    let (mut app, frames) = about_to_go_on(true)?;

    app.wait_for("label:/flow-2 is at check, at work\\.$/")?;

    let train = app.screen().id("id:train")?;

    assert!(train_at(&app, "check")?);
    let frames = frames.lock().expect("no test panics with it");

    assert!(frames.contains(&(train, None)));
    assert!(!frames.contains(&(train, Some(800.0))));
    assert_eq!(app.screen().count("id:ring")?, 0);
    Ok(())
}

#[test]
fn the_stop_of_the_task_asked_is_lit_while_the_run_works() -> Result<(), String> {
    let theme = Theme::default();
    let app = opened(
        at("write", Status::Working),
        vec![workflow()],
        1440.0,
        1080.0,
    )?;
    let stop = |app: &Headless, name: &str| {
        let selector = format!("id:map >> text:/^{name}$/");
        let text = app.screen().span_style(&selector)?.color;
        let id = app.screen().id(&selector)?;
        let nodes = app.screen().layout_nodes();
        let parent = nodes
            .iter()
            .find(|node| node.id == id)
            .ok_or("no stop")?
            .parent;

        Ok::<_, String>((ground(app, &format!("view:{parent}"))?, text))
    };

    assert_eq!(stop(&app, "search")?.0, packed(theme.working));
    assert_eq!(stop(&app, "design")?.0, packed(theme.panel));
    assert_ne!(stop(&app, "search")?.1, stop(&app, "design")?.1);
    assert_eq!(app.screen().count("id:wire")?, 1);
    assert_eq!(
        app.screen()
            .count("label:/flow-2 is at write, at work, with search\\.$/")?,
        1
    );

    let app = opened(
        at("write", Status::Asking),
        vec![workflow()],
        1440.0,
        1080.0,
    )?;

    assert_eq!(stop(&app, "search")?.0, packed(theme.panel));
    assert_eq!(app.screen().count("id:wire")?, 0);
    assert_eq!(
        app.screen()
            .count("label:/flow-2 is at write, waiting for an answer\\.$/")?,
        1
    );
    Ok(())
}
