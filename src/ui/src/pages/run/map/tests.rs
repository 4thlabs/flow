//! The map of the open run, on nsh's headless engine.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use flow_api::{Colour, Run, Status, Theme, WorkflowDetail};
use nsh_core::platform::Idiom;
use nsh_core::prelude::*;
use nsh_core::{Command, MountItem, NodeId, PinchPhase};
use nsh_testing::{DragOptions, Headless, TouchAction, TouchPointer};

use crate::runs::doing;
use crate::scene::{SceneProps, Zoom, config, packed, row, run, start, workflow};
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

/// The box of the station `name` on the screen, from the corner of the place of the map.
fn on_screen(app: &Headless, zoom: &Zoom, name: &str) -> Result<Bounds<Points>, String> {
    zoom.on_screen(app, &station(app, name)?)
}

/// Whether `part` is within the place of the map, to half a point.
fn in_view(app: &Headless, part: Bounds<Points>) -> Result<bool, String> {
    let (_, place) = Zoom::sizes(app)?;

    Ok(part.left() >= px(-0.5)
        && part.top() >= px(-0.5)
        && part.right() <= place.width + px(0.5)
        && part.bottom() <= place.height + px(0.5))
}

/// Whether the middle of `part` is in the middle of the place of the map, to a point, along its width.
fn in_the_middle(app: &Headless, part: Bounds<Points>) -> Result<bool, String> {
    let (_, place) = Zoom::sizes(app)?;

    Ok((part.center().x - place.width / 2.0).abs() <= px(1.0))
}

/// Whether the button `name` takes presses.
fn is_on(app: &Headless, name: &str) -> Result<bool, String> {
    app.screen().enabled(&format!("role:button[{name}]"))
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
    assert!(map.right() <= px(480.0), "{map:?}");
    Ok(())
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

/// The run at work at `state` of a row of ten states, which no panel of the tests shows whole with texts to read.
fn at_step(name: &str, state: &str) -> Run {
    Run {
        workflow: "row".to_owned(),
        state: state.to_owned(),
        ..run(name, "#2", Status::Working)
    }
}

/// The scene of the runs of a row of ten states, whose first one is open, with the button that gives it `then`.
fn in_a_row_then(
    runs: Vec<Run>,
    then: Vec<Vec<Run>>,
    idiom: Idiom,
    width: f32,
) -> Result<Headless, String> {
    let open = runs.first().ok_or("no run")?;
    let label = format!("label:{}, {}", open.name, doing(open));
    let mut config = config(
        width,
        SceneProps {
            runs,
            then,
            feed: Feed::Live,
            workflows: vec![row(10)],
            ..SceneProps::default()
        },
    );

    config.environment.idiom = idiom;

    let mut app = Headless::start(config).map_err(|why| why.to_string())?;

    app.wait_for(&label)?;
    app.press(&label)?;
    app.wait_for("id:map")?;
    app.settle();
    Ok(app)
}

#[test]
fn a_map_is_whole_in_the_middle_of_a_wide_a_narrow_and_a_low_panel() -> Result<(), String> {
    for (width, height) in [(1440.0, 1080.0), (1000.0, 900.0), (1440.0, 560.0)] {
        let mut app = opened(at_step("flow-2", "step-2"), vec![row(4)], width, height)?;
        let app = &mut app;
        let zoom = Zoom::of(app)?;
        let (map, place) = Zoom::sizes(app)?;
        let drawn = zoom.on_screen(app, "id:drawn")?;
        let fits = (place.width / map.width).min(place.height / map.height);

        assert!(
            (zoom.scale - fits.min(1.0)).abs() < 0.001,
            "{width}: {}",
            zoom.scale
        );
        assert!(in_view(app, drawn)?, "{width}: {drawn:?}");
        assert!(in_the_middle(app, drawn)?, "{width}: {drawn:?}");
        assert!(!is_on(app, "Zoom out")? && !is_on(app, "Fit the map")?);
        assert!(is_on(app, "Zoom in")?);
    }

    Ok(())
}

#[test]
fn a_map_too_small_to_read_shows_the_station_of_the_run_and_follows_it() -> Result<(), String> {
    let mut app = in_a_row_then(
        vec![at_step("flow-2", "step-4")],
        vec![
            vec![at_step("flow-2", "step-6")],
            vec![at_step("flow-2", "step-10")],
        ],
        Idiom::Desktop,
        900.0,
    )?;
    let mut zoom = Zoom::of(&mut app)?;

    assert_eq!(zoom.scale, 0.65);
    assert!(in_the_middle(&app, on_screen(&app, &zoom, "step-4")?)?);
    assert!(is_on(&app, "Zoom out")? && is_on(&app, "Fit the map")?);

    app.press("label:Change the runs")?;
    app.settle();
    zoom.follow(&mut app)?;
    assert!(in_the_middle(&app, on_screen(&app, &zoom, "step-6")?)?);

    // The last one is at the edge of the map, which leaves no empty space beyond it.
    app.press("label:Change the runs")?;
    app.settle();
    zoom.follow(&mut app)?;

    let drawn = zoom.on_screen(&app, "id:drawn")?;
    let (_, place) = Zoom::sizes(&app)?;

    assert!(in_view(&app, on_screen(&app, &zoom, "step-10")?)?);
    assert!((drawn.right() - place.width).abs() <= px(0.5), "{drawn:?}");
    Ok(())
}

#[test]
fn the_buttons_zoom_between_the_whole_map_and_twice_its_size() -> Result<(), String> {
    let mut app = in_a_row_then(
        vec![at_step("flow-2", "step-4")],
        Vec::new(),
        Idiom::Desktop,
        900.0,
    )?;
    let mut zoom = Zoom::of(&mut app)?;
    let middle = on_screen(&app, &zoom, "step-4")?.center();

    app.press("role:button[Zoom in]")?;
    zoom.follow(&mut app)?;
    assert!(zoom.scale > 0.65);

    // Around the middle of the place.
    let after = on_screen(&app, &zoom, "step-4")?.center();

    assert!((after.x - middle.x).abs() <= px(1.0), "{after:?}");

    for _ in 0..12 {
        if is_on(&app, "Zoom in")? {
            app.press("role:button[Zoom in]")?;
            zoom.follow(&mut app)?;
        }
    }

    assert_eq!(zoom.scale, 2.0);
    assert!(!is_on(&app, "Zoom in")? && is_on(&app, "Zoom out")?);

    app.press("role:button[Fit the map]")?;
    zoom.follow(&mut app)?;
    assert!(in_view(&app, zoom.on_screen(&app, "id:drawn")?)?);
    assert!(!is_on(&app, "Zoom out")? && !is_on(&app, "Fit the map")?);

    app.press("role:button[Zoom in]")?;
    app.press("role:button[Zoom out]")?;
    zoom.follow(&mut app)?;
    assert!(!is_on(&app, "Zoom out")? && is_on(&app, "Zoom in")?);
    Ok(())
}

#[test]
fn the_whole_map_stays_whole_as_its_panel_changes() -> Result<(), String> {
    let mut app = in_a_row_then(
        vec![at_step("flow-2", "step-4")],
        Vec::new(),
        Idiom::Desktop,
        900.0,
    )?;
    let mut zoom = Zoom::of(&mut app)?;

    app.press("role:button[Fit the map]")?;
    zoom.follow(&mut app)?;

    let narrow = zoom.scale;

    for width in [1440.0, 900.0] {
        app.set_viewport(size(px(width), px(900.0)))?;
        zoom.follow(&mut app)?;

        let (map, place) = Zoom::sizes(&app)?;

        assert!((zoom.scale - place.width / map.width).abs() < 0.001);
        assert!(in_view(&app, zoom.on_screen(&app, "id:drawn")?)?);
    }

    assert!((zoom.scale - narrow).abs() < 0.001);
    Ok(())
}

#[test]
fn a_map_that_the_user_moved_stays_there_and_another_run_begins_again() -> Result<(), String> {
    let first = vec![at_step("flow-2", "step-4"), at_step("flow-3", "step-4")];
    let then = vec![at_step("flow-2", "step-8"), at_step("flow-3", "step-4")];
    let mut app = in_a_row_then(first, vec![then], Idiom::Desktop, 900.0)?;
    let mut zoom = Zoom::of(&mut app)?;

    zoom.zoomed(&mut app, 1.3)?;
    zoom.moved(&mut app, point(px(-40.0), px(0.0)))?;

    let before = on_screen(&app, &zoom, "step-4")?;

    app.press("label:Change the runs")?;
    app.settle();
    zoom.follow(&mut app)?;
    assert_eq!(zoom.scale, 1.3);
    assert_eq!(on_screen(&app, &zoom, "step-4")?, before);

    // A panel of another size keeps the middle of what it showed.
    let middle = |app: &Headless, zoom: &Zoom| -> Result<f32, String> {
        let (_, place) = Zoom::sizes(app)?;

        Ok((on_screen(app, zoom, "step-4")?.center().x - place.width / 2.0).0)
    };
    let from_the_middle = middle(&app, &zoom)?;

    app.set_viewport(size(px(1000.0), px(900.0)))?;
    zoom.follow(&mut app)?;
    assert_eq!(zoom.scale, 1.3);
    assert!((middle(&app, &zoom)? - from_the_middle).abs() <= 1.0);

    app.press("label:flow-3, step-4, at work")?;
    app.settle();

    let zoom = Zoom::of(&mut app)?;

    assert_eq!(zoom.scale, 0.65);
    assert!(in_the_middle(&app, on_screen(&app, &zoom, "step-4")?)?);
    Ok(())
}

#[test]
fn a_map_made_smaller_than_whole_comes_back() -> Result<(), String> {
    let mut app = in_a_row_then(
        vec![at_step("flow-2", "step-4")],
        Vec::new(),
        Idiom::Desktop,
        900.0,
    )?;
    let mut zoom = Zoom::of(&mut app)?;

    zoom.zoomed(&mut app, 0.1)?;

    let (map, place) = Zoom::sizes(&app)?;

    assert!((zoom.scale - place.width / map.width).abs() < 0.001);
    Ok(())
}

#[test]
fn a_pinch_goes_under_the_whole_map_until_the_fingers_lift() -> Result<(), String> {
    let mut app = in_a_row_then(
        vec![at_step("flow-2", "step-4")],
        Vec::new(),
        Idiom::Phone,
        390.0,
    )?;
    let mut zoom = Zoom::of(&mut app)?;
    let finger = |id: u32, x: f32| {
        let down = TouchAction::Down {
            target: "id:map".to_owned(),
            position: Some(point(px(x), px(40.0))),
        };

        TouchPointer::new(id, vec![down])
    };
    let lifted = |id: u32| TouchPointer::new(id, vec![TouchAction::Up]);

    app.touch(&[finger(1, 100.0), finger(2, 200.0)])?;
    zoom.pinched(&mut app, 0.1)?;
    assert_eq!(zoom.scale, 0.1);

    app.touch(&[lifted(1)])?;
    zoom.follow(&mut app)?;
    assert_eq!(zoom.scale, 0.1);

    app.touch(&[lifted(2)])?;
    zoom.follow(&mut app)?;

    let (map, place) = Zoom::sizes(&app)?;

    assert!((zoom.scale - place.width / map.width).abs() < 0.001);

    // The user chose it: the map goes nowhere else.
    assert!(!is_on(&app, "Fit the map")?);
    Ok(())
}

/// The moves of the map that `app` asked for since its commands were cleared, and whether each one glides.
fn glides(app: &Headless) -> Vec<bool> {
    (app.screen().commands().iter())
        .filter_map(|(_, command)| match command {
            Command::ZoomTo { animated, .. } => Some(*animated),
            _ => None,
        })
        .collect()
}

#[test]
fn a_map_is_at_once_where_it_begins_and_glides_from_there_unless_asked_for_less_motion()
-> Result<(), String> {
    for reduce_motion in [false, true] {
        let mut app = in_a_row_then(
            vec![at_step("flow-2", "step-4")],
            Vec::new(),
            Idiom::Desktop,
            900.0,
        )?;

        assert_eq!(glides(&app), [false]);
        app.set_environment("reduce motion", |env| env.reduce_motion = reduce_motion)?;
        app.clear_commands();
        app.press("role:button[Zoom in]")?;
        assert_eq!(glides(&app), [!reduce_motion]);
    }

    Ok(())
}

/// The map of a run that goes from `step-4` to `step-6`, then to `step-8`.
fn on_its_way(idiom: Idiom) -> Result<(Headless, Zoom), String> {
    let then = ["step-6", "step-8"].map(|state| vec![at_step("flow-2", state)]);
    let mut app = in_a_row_then(
        vec![at_step("flow-2", "step-4")],
        then.to_vec(),
        idiom,
        900.0,
    )?;
    let zoom = Zoom::of(&mut app)?;

    Ok((app, zoom))
}

/// The run goes to its next state.
fn goes_on(app: &mut Headless) -> Result<(), String> {
    app.press("label:Change the runs")?;
    app.settle();
    Ok(())
}

#[test]
fn a_pinch_of_a_touchpad_zooms_the_map_which_stays_there() -> Result<(), String> {
    let (mut app, mut zoom) = on_its_way(Idiom::Desktop)?;

    zoom.touchpad(&mut app, PinchPhase::Start);
    zoom.pinched(&mut app, 1.3)?;
    zoom.touchpad(&mut app, PinchPhase::End);

    let before = on_screen(&app, &zoom, "step-4")?;

    goes_on(&mut app)?;
    zoom.follow(&mut app)?;
    assert_eq!(zoom.scale, 1.3);
    assert_eq!(on_screen(&app, &zoom, "step-4")?, before);

    // Smaller than whole, it comes back once the fingers lift, and not before.
    zoom.touchpad(&mut app, PinchPhase::Start);
    zoom.pinched(&mut app, 0.1)?;
    assert_eq!(zoom.scale, 0.1);

    zoom.touchpad(&mut app, PinchPhase::End);
    zoom.follow(&mut app)?;

    let (map, place) = Zoom::sizes(&app)?;

    assert!((zoom.scale - place.width / map.width).abs() < 0.001);
    Ok(())
}

#[test]
fn a_move_that_no_event_tells_is_the_one_of_the_user() -> Result<(), String> {
    let (mut app, mut zoom) = on_its_way(Idiom::Desktop)?;

    zoom.slid(&mut app, point(px(-80.0), px(0.0)))?;

    let middle = |app: &Headless, zoom: &Zoom| -> Result<f32, String> {
        let (_, place) = Zoom::sizes(app)?;
        let station = on_screen(app, zoom, "step-4")?.center();

        Ok((station.x - place.width / 2.0).0 / zoom.scale)
    };
    let before = middle(&app, &zoom)?;

    // Around the same point, and not the one where flow left it.
    app.press("role:button[Zoom in]")?;
    zoom.follow(&mut app)?;
    assert!((middle(&app, &zoom)? - before).abs() <= 1.0);

    goes_on(&mut app)?;
    zoom.follow(&mut app)?;
    assert!((middle(&app, &zoom)? - before).abs() <= 1.0);
    Ok(())
}

#[test]
fn a_tap_or_a_wheel_that_moves_nothing_lets_the_map_go_on_with_its_run() -> Result<(), String> {
    for idiom in [Idiom::Phone, Idiom::Desktop] {
        let (mut app, mut zoom) = on_its_way(idiom)?;

        goes_on(&mut app)?;
        zoom.halfway(&mut app)?;

        if idiom == Idiom::Phone {
            let down = TouchAction::Down {
                target: "id:map".to_owned(),
                position: Some(point(px(20.0), px(20.0))),
            };

            app.touch(&[TouchPointer::new(1, vec![down, TouchAction::Up])])?;
        } else {
            zoom.turned(&mut app)?;
        }

        zoom.halfway(&mut app)?;
        zoom.follow(&mut app)?;
        assert!(in_the_middle(&app, on_screen(&app, &zoom, "step-6")?)?);

        goes_on(&mut app)?;
        zoom.follow(&mut app)?;
        assert!(in_the_middle(&app, on_screen(&app, &zoom, "step-8")?)?);
    }

    Ok(())
}

#[test]
fn a_tap_does_not_hurry_the_map_that_becomes_whole() -> Result<(), String> {
    let (mut app, mut zoom) = on_its_way(Idiom::Phone)?;

    app.press("role:button[Fit the map]")?;
    zoom.halfway(&mut app)?;
    app.clear_commands();

    let down = TouchAction::Down {
        target: "id:map".to_owned(),
        position: Some(point(px(20.0), px(20.0))),
    };

    app.touch(&[TouchPointer::new(1, vec![down, TouchAction::Up])])?;
    assert!(glides(&app).is_empty());
    Ok(())
}

#[test]
fn a_move_after_the_map_was_sent_where_it_is_already_is_the_one_of_the_user() -> Result<(), String>
{
    // The first two states show at the same place, the start of the map, and a platform says nothing of no move.
    let then = ["step-2", "step-8"].map(|state| vec![at_step("flow-2", state)]);
    let mut app = in_a_row_then(
        vec![at_step("flow-2", "step-1")],
        then.to_vec(),
        Idiom::Desktop,
        900.0,
    )?;
    let mut zoom = Zoom::of(&mut app)?;

    goes_on(&mut app)?;
    assert_eq!(glides(&app), [true]);
    app.clear_commands();
    zoom.slid(&mut app, point(px(80.0), px(0.0)))?;

    let before = on_screen(&app, &zoom, "step-4")?;

    goes_on(&mut app)?;
    zoom.follow(&mut app)?;
    assert_eq!(on_screen(&app, &zoom, "step-4")?, before);
    Ok(())
}

#[test]
fn a_map_that_lost_its_place_while_hidden_goes_back_there() -> Result<(), String> {
    let mut app = in_a_row_then(
        vec![at_step("flow-2", "step-4")],
        vec![vec![at_step("flow-2", "step-6")]],
        Idiom::Phone,
        390.0,
    )?;
    let mut zoom = Zoom::of(&mut app)?;

    app.press("role:tab[Story]")?;
    app.press("role:tab[Map]")?;

    // The platform says so once the map has its room again, and before it goes where it is sent.
    zoom.slid(&mut app, point(px(-2000.0), px(0.0)))?;
    assert!(in_the_middle(&app, on_screen(&app, &zoom, "step-4")?)?);

    goes_on(&mut app)?;
    zoom.follow(&mut app)?;
    assert!(in_the_middle(&app, on_screen(&app, &zoom, "step-6")?)?);
    Ok(())
}

#[test]
fn a_gesture_takes_the_map_from_where_it_was_going() -> Result<(), String> {
    for is_key in [true, false] {
        let (mut app, mut zoom) = on_its_way(Idiom::Desktop)?;

        goes_on(&mut app)?;
        zoom.halfway(&mut app)?;
        app.clear_commands();

        if is_key {
            zoom.arrow(&mut app);
        } else {
            zoom.touchpad(&mut app, PinchPhase::Start);
            zoom.touchpad(&mut app, PinchPhase::End);
        }

        zoom.slid(&mut app, point(px(-60.0), px(0.0)))?;

        let before = on_screen(&app, &zoom, "step-4")?;

        goes_on(&mut app)?;
        zoom.follow(&mut app)?;
        assert_eq!(on_screen(&app, &zoom, "step-4")?, before, "{is_key}");
    }

    Ok(())
}

#[test]
fn a_mouse_presses_a_station_or_pulls_the_map_and_never_both() -> Result<(), String> {
    // How far the mouse goes, in steps of 10 points at most, whether it still presses, and how far the map goes, which
    // begins with the step after the one that ends the press.
    for (by, is_press, moves) in [
        (5.0, true, 0.0..=0.0),
        (8.0, true, 0.0..=0.0),
        (10.5, false, 0.0..=0.0),
        (21.0, false, 5.0..=21.0),
        (60.0, false, 40.0..=60.0),
    ] {
        let (mut app, mut zoom) = on_its_way(Idiom::Desktop)?;
        let before = on_screen(&app, &zoom, "step-4")?.left();

        app.drag(
            "label:step-4",
            point(px(-by), px(0.0)),
            DragOptions::default(),
        )?;
        zoom.follow(&mut app)?;

        let moved = (before - on_screen(&app, &zoom, "step-4")?.left()).0;
        let states = app.screen().count("id:panel")?;

        assert!(moves.contains(&moved), "{by}: {moved}");
        assert_eq!(states, usize::from(is_press), "{by}");
    }

    Ok(())
}

#[test]
fn the_state_of_a_station_closes_once_the_station_is_out_of_view() -> Result<(), String> {
    let (mut app, mut zoom) = on_its_way(Idiom::Desktop)?;

    app.press("label:step-4")?;
    app.wait_for("id:panel")?;

    let station = on_screen(&app, &zoom, "step-4")?;

    // A part of it is still there.
    zoom.moved(&mut app, point(station.right() - px(5.0), px(0.0)))?;
    assert_eq!(app.screen().count("id:panel")?, 1);

    zoom.moved(&mut app, point(px(10.0), px(0.0)))?;
    app.wait_until("no state", Duration::from_secs(5), |screen| {
        screen.count("id:panel") == Ok(0)
    })?;

    // It does not open again as its station comes back.
    zoom.moved(&mut app, point(px(-60.0), px(0.0)))?;
    assert_eq!(app.screen().count("id:panel")?, 0);
    Ok(())
}

#[test]
fn the_state_of_a_station_is_beside_it_at_any_scale() -> Result<(), String> {
    // The map is smaller than its panel, with space around it.
    let mut app = opened(
        run("flow-2", "#2", Status::Working),
        vec![workflow()],
        1440.0,
        960.0,
    )?;
    let mut zoom = Zoom::of(&mut app)?;

    for scale in [None, Some(1.4)] {
        if let Some(scale) = scale {
            zoom.zoomed(&mut app, scale)?;
        }

        app.press("label:check")?;
        app.wait_for("id:panel")?;

        let place = app.screen().layout("id:map")?.ok_or("no map")?.bounds;
        let state = app.screen().layout("id:panel")?.ok_or("no state")?.bounds - place.origin;
        let station = on_screen(&app, &zoom, "check")?;
        let below = (state.top() - station.bottom()).0;
        let aside = (state.center().x - station.center().x).0;

        // A map that moved by less than a point is where it was.
        assert!((below - 6.0).abs() < 2.0, "{scale:?}: {below}");
        assert!(aside.abs() < 2.0, "{scale:?}: {aside}");
        app.press_key("escape")?;
    }

    Ok(())
}

/// Presses Tab until the station `name` is in view.
fn tab_to(app: &mut Headless, zoom: &mut Zoom, name: &str) -> Result<(), String> {
    for _ in 0..60 {
        if in_view(app, on_screen(app, zoom, name)?)? {
            return Ok(());
        }

        app.press_key("tab")?;
        zoom.follow(app)?;
    }

    Err(format!("{name} never comes into view"))
}

#[test]
fn the_keyboard_brings_a_station_into_view() -> Result<(), String> {
    let mut app = in_a_row_then(
        vec![at_step("flow-2", "step-1")],
        Vec::new(),
        Idiom::Desktop,
        900.0,
    )?;
    let mut zoom = Zoom::of(&mut app)?;

    assert!(!in_view(&app, on_screen(&app, &zoom, "step-9")?)?);
    tab_to(&mut app, &mut zoom, "step-9")?;
    assert_eq!(zoom.scale, 0.65);

    // It is the one that the keys are on.
    app.press_key("enter")?;
    app.wait_for("id:panel >> text:step-9")?;
    Ok(())
}

#[test]
fn the_keys_stay_on_the_buttons_of_the_map() -> Result<(), String> {
    let mut app = in_a_row_then(
        vec![at_step("flow-2", "step-1")],
        Vec::new(),
        Idiom::Desktop,
        900.0,
    )?;
    let mut zoom = Zoom::of(&mut app)?;

    // The bar is after the last station, and the arrows go along it.
    tab_to(&mut app, &mut zoom, "step-10")?;
    app.press_key("tab")?;
    app.press_key("right")?;
    app.press_key("right")?;
    app.press_key("enter")?;
    zoom.follow(&mut app)?;
    assert!(!is_on(&app, "Fit the map")?);

    // `Fit the map` does nothing more: the keys are on the one that zooms in.
    let whole = zoom.scale;

    app.press_key("enter")?;
    zoom.follow(&mut app)?;
    assert!(zoom.scale > whole, "{whole}");
    Ok(())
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
