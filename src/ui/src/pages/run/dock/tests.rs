//! The dock of the open run, as the user lays it out, and as the next UI finds it on the same storage.

use std::sync::Arc;

use flow_api::{FileChange, Status};
use nsh_core::platform::Idiom;
use nsh_core::prelude::*;
use nsh_testing::{DragOptions, Headless, MemoryStorage};

use crate::panels::Panel;
use crate::scene::{
    Calls, SceneProps, Zoom, adding, changes, config, file, question, runs, says, shown, workflow,
};
use crate::store::Feed;

/// The windows of the two forms of the dock: the columns leave it its room, or less than its compact form takes.
const WIDE: f32 = 1440.0;
const COMPACT: f32 = 900.0;

/// What the group of the story keeps under a map pulled high, from the top of its tabs: they are 4 points in it.
const LAST: Points = px(156.0);

/// The height of the window of a scene.
const HIGH: f32 = 960.0;

const PANELS: &str = "role:button[Panels]";
const CHANGES: &str = "runs_changes";
/// The place of the group of the story, which scrolls it: the middle of the whole story is out of the window.
const STORY: &str = "role:tabpanel >> nth=1";

const OTHER: &str = "label:flow-2, write, at work";

/// The tabs as the dock has them at first, row by row, from the top.
const FIRST: [&[&str]; 2] = [&["Map"], &["Story", "Changes", "Findings", "Details"]];

/// What the scenes of the dock show: a run that asks, open, with a story longer than any window.
fn props() -> SceneProps {
    let asked = question("Where does the token stay?", &["In the page", "Nowhere"]);
    let mut detail = shown(Status::Asking, vec![asked]);

    detail.worktree = Some("worktrees/flow-3".to_owned());

    SceneProps {
        runs: runs(),
        detail: Some(detail),
        story: Some((1..=60).map(|n| says(n, "write", "It is done.")).collect()),
        feed: Feed::Live,
        branch: vec![changes()],
        ..SceneProps::default()
    }
}

/// The scene of `props`, in a window `width` wide, on what `storage` keeps.
fn scene(width: f32, storage: &Arc<MemoryStorage>, props: SceneProps) -> Result<Headless, String> {
    let mut config = config(width, props);

    config.storage = Some(storage.clone());

    let mut app = Headless::start(config).map_err(|why| why.to_string())?;

    app.wait_for("id:dock")?;
    Ok(app)
}

/// The dock in a window `width` wide, on what `storage` keeps, as the UI opens again.
fn opened(width: f32, storage: &Arc<MemoryStorage>) -> Result<Headless, String> {
    scene(width, storage, props())
}

fn empty() -> Arc<MemoryStorage> {
    MemoryStorage::new([])
}

/// A storage that keeps `kept` as the layout of the panels.
fn keeping(kept: &str) -> Arc<MemoryStorage> {
    MemoryStorage::new([("panels".to_owned(), kept.to_owned())])
}

/// What `storage` keeps of the panels.
fn kept(storage: &Arc<MemoryStorage>) -> Result<serde_json::Value, String> {
    let entries = storage.entries();
    let kept = entries.get("panels").ok_or("no layout is kept")?;

    serde_json::from_str(kept).map_err(|why| why.to_string())
}

fn tab(name: &str) -> String {
    format!("role:tab[{name}]")
}

fn bounds(app: &Headless, selector: &str) -> Result<Bounds<Points>, String> {
    let layout = app.screen().layout(selector)?;

    Ok(layout.ok_or_else(|| format!("no {selector}"))?.bounds)
}

/// The tabs of the dock, row by row from the top, each from the left.
fn rows(app: &Headless) -> Result<Vec<Vec<&'static str>>, String> {
    let mut tabs = Vec::new();

    for panel in Panel::SHOWN {
        if app.screen().matches(&tab(panel.name()))? {
            let at = bounds(app, &tab(panel.name()))?.origin;

            tabs.push((at.y.0.round(), at.x.0.round(), panel.name()));
        }
    }

    tabs.sort_by(|a, b| a.partial_cmp(b).expect("finite places"));

    Ok(tabs
        .chunk_by(|a, b| a.0 == b.0)
        .map(|row| row.iter().map(|(_, _, name)| *name).collect())
        .collect())
}

/// Whether every tab of the dock is in the window, from its top to its bottom, and there is one.
fn in_window(app: &Headless) -> Result<bool, String> {
    let mut tabs = Vec::new();

    for panel in Panel::SHOWN {
        if app.screen().matches(&tab(panel.name()))? {
            tabs.push(bounds(app, &tab(panel.name()))?);
        }
    }

    let is_in = |tab: &Bounds<Points>| tab.top() >= px(0.0) && tab.bottom() <= px(HIGH);

    Ok(!tabs.is_empty() && tabs.iter().all(is_in))
}

/// Pulls the line under the map by `down`.
fn pull_line(app: &mut Headless, down: f32) -> Result<(), String> {
    let line = "role:splitter[Resize the panels]";

    app.drag(line, point(px(0.0), px(down)), DragOptions::default())
}

/// How high the group of the map is, its tab included.
fn map_height(app: &Headless) -> Result<f32, String> {
    let top = bounds(app, &tab("Map"))?.top();

    Ok((bounds(app, &tab("Story"))?.top() - top).0.round())
}

/// Pulls the tab `name` to `to`, a point of the window.
fn pull(app: &mut Headless, name: &str, to: Point<Points>) -> Result<(), String> {
    let from = bounds(app, &tab(name))?.center();

    app.drag(&tab(name), to - from, DragOptions::default())
}

/// Opens the menu of the panels, and presses its row `name`.
fn choose(app: &mut Headless, name: &str) -> Result<(), String> {
    app.press(PANELS)?;
    app.wait_for("role:menu")?;
    app.press(&format!("role:menu >> text:{name}"))
}

/// Whether the panel that holds `id` shows.
fn has_room(app: &Headless, id: &str) -> Result<bool, String> {
    let layout = app.screen().layout(id)?;

    Ok(layout.is_some_and(|layout| layout.bounds.size.height > px(0.0)))
}

#[test]
fn the_user_moves_a_panel_closes_it_opens_it_again_and_finds_it_the_next_time() -> Result<(), String>
{
    let storage = empty();
    let mut app = opened(WIDE, &storage)?;

    assert_eq!(rows(&app)?, FIRST);

    // Beside the map, in its group.
    let map = bounds(&app, &tab("Map"))?;

    pull(
        &mut app,
        "Details",
        point(map.right() + px(60.0), map.center().y),
    )?;

    let moved: [&[&str]; 2] = [&["Map", "Details"], &["Story", "Changes", "Findings"]];

    assert_eq!(rows(&app)?, moved);
    assert!(app.screen().selected(&tab("Details"))?);
    assert_eq!(rows(&opened(WIDE, &storage)?)?, moved);

    // By the cross of its group.
    app.press("role:button[Close Details]")?;

    let closed: [&[&str]; 2] = [&["Map"], &["Story", "Changes", "Findings"]];

    assert_eq!(rows(&app)?, closed);

    let mut app = opened(WIDE, &storage)?;

    assert_eq!(rows(&app)?, closed);

    // By the menu, in the next UI: it comes in the group of the others, and shows.
    choose(&mut app, "Details")?;
    assert_eq!(rows(&app)?, FIRST);
    assert!(app.screen().selected(&tab("Details"))?);
    assert!(has_room(&app, "id:details")?);
    assert_eq!(rows(&opened(WIDE, &storage)?)?, FIRST);
    Ok(())
}

#[test]
fn the_map_comes_back_above_the_others() -> Result<(), String> {
    for width in [WIDE, COMPACT] {
        let storage = empty();
        let mut app = opened(width, &storage)?;

        // The user is at another one.
        app.press(&tab("Details"))?;
        choose(&mut app, "Map")?;
        assert!(!app.screen().matches(&tab("Map"))?, "{width}");
        choose(&mut app, "Map")?;
        assert!(app.screen().selected(&tab("Map"))?, "{width}");

        // The layout is the same in both forms.
        app.set_viewport(size(px(WIDE), px(960.0)))?;
        assert_eq!(rows(&app)?, FIRST, "{width}");
    }

    Ok(())
}

#[test]
fn a_tab_pulled_to_an_edge_splits_its_group_by_a_line_that_the_ui_finds_again() -> Result<(), String>
{
    let storage = empty();
    let mut app = opened(WIDE, &storage)?;
    let story = bounds(&app, "id:dock")?;

    assert_eq!(app.screen().count("role:splitter[Resize the panels]")?, 1);
    pull(
        &mut app,
        "Findings",
        point(story.right() - px(20.0), story.bottom() - px(120.0)),
    )?;

    // Two groups side by side, each with what it shows.
    let half = bounds(&app, &tab("Findings"))?.left();

    assert!(half > story.center().x, "{half:?} in {story:?}");
    assert!(has_room(&app, "id:story")?);
    assert!(app.screen().selected(&tab("Story"))? && app.screen().selected(&tab("Findings"))?);
    assert_eq!(app.screen().count("role:splitter[Resize the panels]")?, 2);

    // The line between them, as far as the user pulls it.
    let between = "role:splitter[Resize the panels] >> nth=1";
    let line = match bounds(&app, between)? {
        line if line.size.height > line.size.width => between,
        _ => "role:splitter[Resize the panels] >> nth=0",
    };

    app.drag(line, point(px(-90.0), px(0.0)), DragOptions::default())?;

    let pulled = bounds(&app, &tab("Findings"))?.left();

    assert_eq!(pulled, half - px(90.0));
    assert_eq!(
        bounds(&opened(WIDE, &storage)?, &tab("Findings"))?.left(),
        pulled
    );
    Ok(())
}

/// Each is not what flow writes: JSON cut short, no such JSON, a panel that flow does not know, no panel that shows,
/// the chat among the others, another dock, and sizes that are no number of points.
#[test]
fn a_layout_that_cannot_be_read_gives_the_first_one() -> Result<(), String> {
    let leaf = |panel: &str| {
        format!(r#"{{"panel_name":"Panel","children":[],"info":{{"panel":{{"id":"{panel}"}}}}}}"#)
    };
    let tabs = |panels: &[&str]| {
        let panels: Vec<String> = panels.iter().map(|panel| leaf(panel)).collect();

        format!(
            r#"{{"panel_name":"TabPanel","children":[{}],"info":{{"tabs":{{"active_index":0}}}}}}"#,
            panels.join(",")
        )
    };
    let split = |sizes: &str| {
        format!(
            r#"{{"panel_name":"StackPanel","children":[{},{}],"info":{{"stack":{{"sizes":[{sizes}],"axis":1}}}}}}"#,
            tabs(&["map"]),
            tabs(&["story"]),
        )
    };
    let area = |center: &str| format!(r#"{{"version":null,"center":{center}}}"#);

    // As it is written, it is read.
    let read = opened(WIDE, &keeping(&area(&split("150.0,300.0"))))?;

    assert_eq!(rows(&read)?, [["Map"], ["Story"]]);

    for unread in [
        String::new(),
        "{".to_owned(),
        "null".to_owned(),
        r#"{"center":{"panel_name":"#.to_owned(),
        area(&tabs(&["map", "other"])),
        area(&tabs(&["story", "chat"])),
        area(&tabs(&[])),
        area(&split("1e39,300.0")),
        area(&split("NaN,300.0")),
        area(&split("-150.0,300.0")),
        area(&split("10001.0,300.0")),
        area(&split("3e38,3e38")),
        format!(
            r#"{{"center":{},"left_dock":{{"panel":{},"placement":"left","size":300.0,"open":true}}}}"#,
            tabs(&["story"]),
            tabs(&["map"])
        ),
        format!(
            r#"{{"center":{},"right_dock":{{"panel":{},"placement":"right","size":300.0,"open":true}}}}"#,
            tabs(&["story"]),
            tabs(&["map"])
        ),
        format!(
            r#"{{"center":{},"right_dock":{{"panel":{},"placement":"right","size":1e39,"open":true}}}}"#,
            tabs(&["story"]),
            tabs(&["chat"])
        ),
    ] {
        assert_eq!(rows(&opened(WIDE, &keeping(&unread))?)?, FIRST, "{unread}");
    }

    Ok(())
}

/// nsh cleans what it reads: none of these stops the UI, in either form, nor as the user acts on it.
#[test]
fn no_layout_kept_stops_the_ui() -> Result<(), String> {
    let leaf = r#"{"panel_name":"Panel","children":[],"info":{"panel":{"id":"story"}}}"#;
    let map = r#"{"panel_name":"Panel","children":[],"info":{"panel":{"id":"map"}}}"#;
    let tabs = |children: &str, active: &str| {
        format!(
            r#"{{"panel_name":"TabPanel","children":[{children}],"info":{{"tabs":{{"active_index":{active}}}}}}}"#
        )
    };
    let split = |children: &str, sizes: &str, axis: &str| {
        format!(
            r#"{{"panel_name":"StackPanel","children":[{children}],
                "info":{{"stack":{{"sizes":[{sizes}],"axis":{axis}}}}}}}"#
        )
    };
    let two = format!("{},{}", tabs(map, "0"), tabs(leaf, "0"));
    // As deep as serde_json reads, and deeper.
    let deep =
        |depth: usize| (0..depth).fold(tabs(leaf, "0"), |inner, _| split(&inner, "10.0", "1"));

    for center in [
        split(&two, "-500.0,-1.0", "1"),
        split(&two, "3e38,3e38", "0"),
        split(&two, "0.0,0.0", "1"),
        split(&two, "", "1"),
        split(&two, "1.0,2.0,3.0,4.0", "1"),
        split(&two, "100.0,100.0", "7"),
        split(&two, "100.0,100.0", "-1"),
        split("", "", "1"),
        split(&format!("{two},{two}"), "1.0,1.0,1.0,1.0", "0"),
        tabs(leaf, "18446744073709551615"),
        tabs(leaf, "-1"),
        tabs(&format!("{leaf},{leaf},{map}"), "9"),
        tabs(&tabs(leaf, "0"), "0"),
        leaf.to_owned(),
        deep(20),
        deep(39),
        deep(200),
    ] {
        for width in [WIDE, COMPACT] {
            let storage = keeping(&format!(r#"{{"center":{center}}}"#));
            let mut app = scene(
                width,
                &storage,
                SceneProps {
                    story: None,
                    ..props()
                },
            )?;

            // A panel shows, whatever was read, in the window, and all of them open.
            assert!(in_window(&app)?, "{width}: {center}");

            for panel in Panel::SHOWN {
                if !app.screen().matches(&tab(panel.name()))? {
                    choose(&mut app, panel.name())?;
                }

                assert!(
                    app.screen().matches(&tab(panel.name()))?,
                    "{width}: {center}"
                );
            }

            choose(&mut app, "Reset the layout")?;
            app.set_viewport(size(px(WIDE), px(960.0)))?;
            assert_eq!(rows(&app)?, FIRST, "{width}: {center}");
        }
    }

    Ok(())
}

#[test]
fn the_layout_is_given_back_with_the_widths_of_the_columns() -> Result<(), String> {
    let storage = MemoryStorage::new([("widths".to_owned(), "300 400".to_owned())]);
    let mut app = opened(WIDE, &storage)?;
    let map = bounds(&app, &tab("Map"))?;

    assert_eq!(bounds(&app, "id:side")?.size.width, px(300.0));
    pull(
        &mut app,
        "Story",
        point(map.right() + px(60.0), map.center().y),
    )?;
    app.press("role:button[Close Story]")?;
    assert_ne!(rows(&app)?, FIRST);
    choose(&mut app, "Reset the layout")?;

    for app in [app, opened(WIDE, &storage)?] {
        assert_eq!(rows(&app)?, FIRST);
        assert!(app.screen().selected(&tab("Story"))?);
        assert_eq!(bounds(&app, "id:side")?.size.width, px(224.0));
        assert_eq!(bounds(&app, "id:runs")?.size.width, px(300.0));
    }

    Ok(())
}

#[test]
fn the_last_panel_open_does_not_close() -> Result<(), String> {
    for width in [WIDE, COMPACT] {
        let mut app = opened(width, &empty())?;

        for name in ["Map", "Story", "Changes", "Findings"] {
            choose(&mut app, name)?;
        }

        assert_eq!(rows(&app)?, [["Details"]], "{width}");
        assert!(!app.screen().matches("role:button[Close Details]")?);
        app.press(PANELS)?;
        app.wait_for("role:menu")?;
        assert!(!app.screen().enabled("role:menuitemcheckbox[Details]")?);
        assert!(app.screen().enabled("role:menuitemcheckbox[Map]")?);
    }

    Ok(())
}

/// Its place is at the right of the others, for the day it has a screen: until then nothing of it shows, and no tab
/// goes there.
#[test]
fn the_chat_keeps_its_place_and_shows_nowhere() -> Result<(), String> {
    for width in [WIDE, COMPACT] {
        let storage = empty();
        let mut app = opened(width, &storage)?;
        let dock = bounds(&app, "id:dock")?;

        pull(
            &mut app,
            if width == WIDE { "Findings" } else { "Map" },
            point(dock.right() - px(2.0), dock.bottom() - px(100.0)),
        )?;
        choose(&mut app, "Changes")?;
        app.press(PANELS)?;
        app.wait_for("role:menu")?;
        assert!(!app.screen().texts().contains(&"Chat"), "{width}");

        // The panels go to the right edge of the window, and no line is there.
        assert_eq!(dock.right(), px(width));
        assert!(bounds(&app, "role:tabpanel >> nth=0")?.right() >= dock.right() - px(1.0));

        let right = &kept(&storage)?["right_dock"];

        assert_eq!(right["size"], 320.0, "{width}: {right}");
        assert_eq!(right["panel"]["children"].as_array().map(Vec::len), Some(1));
        assert_eq!(right["panel"]["children"][0]["info"]["panel"]["id"], "chat");
    }

    // One kept with no chat gives it its place again, as the user lays the others out.
    let storage = empty();

    choose(&mut opened(WIDE, &storage)?, "Map")?;

    let mut without = kept(&storage)?;

    without["right_dock"].take();

    let storage = keeping(&without.to_string());
    let mut app = opened(WIDE, &storage)?;

    assert_eq!(rows(&app)?, [FIRST[1]]);
    choose(&mut app, "Map")?;
    assert_eq!(kept(&storage)?["right_dock"]["size"], 320.0);
    Ok(())
}

/// nsh places every panel, those behind the one that shows too: the changes are read once theirs shows, and no more
/// once it does not, in both forms of the dock, and as it takes the other one.
#[test]
fn a_panel_reads_flow_only_while_it_shows() -> Result<(), String> {
    let calls = Calls::default();
    let props = || SceneProps {
        then: vec![runs(); 9],
        calls: calls.clone(),
        branch: vec![changes(); 9],
        ..props()
    };
    let asked = |app: &mut Headless| -> Result<usize, String> {
        let before = calls.of(CHANGES);

        app.press("label:Change the runs")?;
        Ok(calls.of(CHANGES) - before)
    };

    for width in [WIDE, COMPACT] {
        let before = calls.of(CHANGES);
        let mut app = scene(width, &empty(), props())?;

        assert_eq!(asked(&mut app)?, 0, "{width}: it never showed");
        assert_eq!(calls.of(CHANGES), before);
        app.press(&tab("Changes"))?;
        app.wait_for("id:files")?;
        assert_eq!(calls.of(CHANGES), before + 1);
        assert_eq!(asked(&mut app)?, 1, "{width}: it shows");
        app.press(&tab("Story"))?;
        assert_eq!(asked(&mut app)?, 0, "{width}: another one shows");
    }

    // It shows in its group, behind which the compact form puts all the others but one.
    let mut app = scene(WIDE, &empty(), props())?;

    app.press(&tab("Changes"))?;
    app.wait_for("id:files")?;
    app.press(&tab("Map"))?;
    app.set_viewport(size(px(COMPACT), px(960.0)))?;
    assert!(app.screen().selected(&tab("Map"))?);
    assert!(!has_room(&app, "id:files")?);
    assert_eq!(asked(&mut app)?, 0);

    // In a group of its own, it reads beside the story, and keeps what it read as it goes there.
    app.set_viewport(size(px(WIDE), px(960.0)))?;

    let dock = bounds(&app, "id:dock")?;
    let before = calls.of(CHANGES);

    app.press("label:new.rs")?;
    app.wait_for("text:fn new() {}")?;
    pull(
        &mut app,
        "Changes",
        point(dock.right() - px(20.0), dock.bottom() - px(120.0)),
    )?;
    assert!(has_room(&app, "id:files")?);
    assert_eq!(calls.of(CHANGES), before, "read again as it moved");
    assert!(app.screen().selected("label:new.rs")?);
    assert_eq!(asked(&mut app)?, 1);
    Ok(())
}

/// How far the story is scrolled, in the second group.
fn scrolled(app: &Headless) -> Result<f32, String> {
    let place = bounds(app, STORY)?.top();

    Ok((place - bounds(app, "id:story")?.top()).0.round())
}

#[test]
fn another_run_keeps_the_layout_and_the_tabs_and_begins_at_its_top() -> Result<(), String> {
    let mut app = scene(
        WIDE,
        &empty(),
        SceneProps {
            then: vec![runs()],
            branch: vec![changes(); 9],
            ..props()
        },
    )?;
    let dock = bounds(&app, "id:dock")?;

    // The findings beside the story, and the details in front of what is left.
    pull(
        &mut app,
        "Findings",
        point(dock.right() - px(20.0), dock.bottom() - px(120.0)),
    )?;

    app.wheel(STORY, point(px(0.0), px(500.0)))?;
    assert_eq!(scrolled(&app)?, 500.0);

    let places = |app: &Headless| -> Result<Vec<Bounds<Points>>, String> {
        let tabs = Panel::SHOWN.iter();

        tabs.map(|panel| bounds(app, &tab(panel.name()))).collect()
    };
    let laid_out = places(&app)?;

    app.press(OTHER)?;
    app.wait_for("id:open >> text:/^write, at work,/")?;
    app.press("label:flow-3, Asks you a question")?;
    app.press("label:Change the runs")?;
    app.wait_for("text:Where does the token stay?")?;
    assert_eq!(scrolled(&app)?, 0.0);
    assert!(app.screen().selected(&tab("Findings"))? && app.screen().selected(&tab("Story"))?);
    assert_eq!(places(&app)?, laid_out);

    // The changes of the other run begin at their first file.
    app.press(&tab("Changes"))?;
    app.wait_for("label:new.rs")?;
    app.press("label:new.rs")?;
    assert!(app.screen().selected("label:new.rs")?);
    app.press(OTHER)?;
    app.wait_for("id:open >> text:/^write, at work,/")?;
    app.wait_for("label:added.rs")?;
    assert!(app.screen().selected(&tab("Changes"))?);
    assert!(app.screen().selected("label:added.rs")?);
    Ok(())
}

/// What the user opened, and where they were, are still there as the dock takes its other form, and as the panel moves.
#[test]
fn a_panel_stays_where_it_is_scrolled() -> Result<(), String> {
    let long = "A long line of the story. ".repeat(40);
    let mut props = props();

    if let Some(story) = &mut props.story {
        story.push(says(61, "write", &long));
    }

    let mut app = scene(WIDE, &empty(), props)?;

    app.press("text:Show all")?;
    app.wait_for("text:Show less")?;
    app.wheel(STORY, point(px(0.0), px(700.0)))?;
    assert_eq!(scrolled(&app)?, 700.0);

    for width in [COMPACT, 700.0, WIDE] {
        app.set_viewport(size(px(width), px(960.0)))?;
        app.press(&tab("Story"))?;
        assert!(app.shows("Show less"), "{width}");

        let dock = bounds(&app, "id:dock")?;
        let story = bounds(&app, "id:story")?;

        assert!(
            story.top() < dock.top() - px(300.0),
            "{width}: {story:?} in {dock:?}"
        );
    }

    // Behind another one, then in front again.
    app.press(&tab("Details"))?;
    app.press(&tab("Story"))?;
    assert_eq!(scrolled(&app)?, 700.0);

    // In another group.
    let map = bounds(&app, &tab("Map"))?;
    let top = bounds(&app, "id:dock")?.top();

    pull(
        &mut app,
        "Story",
        point(map.right() + px(60.0), map.center().y),
    )?;
    assert!(app.shows("Show less"));
    assert!(bounds(&app, "id:story")?.top() < top - px(500.0));
    Ok(())
}

#[test]
fn the_map_stays_where_the_user_put_it_with_its_station_open() -> Result<(), String> {
    let props = SceneProps {
        workflows: vec![workflow()],
        ..props()
    };
    let mut app = scene(WIDE, &empty(), props)?;
    let mut zoom = Zoom::of(&mut app)?;

    zoom.zoomed(&mut app, 1.7)?;
    zoom.moved(&mut app, point(px(30.0), px(20.0)))?;

    let middle = |app: &Headless, zoom: &Zoom| -> Result<Point<Points>, String> {
        let (_, place) = Zoom::sizes(app)?;
        let corner = zoom.on_screen(app, "id:drawn")?.origin;

        Ok(point(
            (place.width / 2.0 - corner.x) / zoom.scale,
            (place.height / 2.0 - corner.y) / zoom.scale,
        ))
    };
    let before = middle(&app, &zoom)?;
    let is_kept = |app: &Headless, zoom: &Zoom| -> Result<bool, String> {
        let moved = middle(app, zoom)? - before;

        // In a place as large, the same point is in its middle: the map ends sooner in a larger one.
        Ok(zoom.scale == 1.7 && moved.x.abs() <= px(1.0))
    };

    assert!(is_kept(&app, &zoom)?);

    // In the group of the others.
    let details = bounds(&app, &tab("Details"))?;

    pull(
        &mut app,
        "Map",
        point(details.right() + px(60.0), details.center().y),
    )?;
    assert_eq!(rows(&app)?.len(), 1);
    zoom.follow(&mut app)?;
    assert!(is_kept(&app, &zoom)?);

    // In the other form of the dock, as the window changes: nothing is pressed, which would close the state.
    app.press("label:check")?;
    app.wait_for("id:panel >> text:check")?;
    app.set_viewport(size(px(COMPACT), px(HIGH)))?;
    zoom.follow(&mut app)?;
    assert!(is_kept(&app, &zoom)?);
    assert!(app.screen().matches("id:panel >> text:check")?);
    Ok(())
}

#[test]
fn the_details_say_what_flow_knows_of_the_run() -> Result<(), String> {
    let mut app = opened(WIDE, &empty())?;

    app.press(&tab("Details"))?;

    let texts = app.screen().match_texts("id:details")?;

    for (name, value) in [
        ("Repository", "4thlabs/flow"),
        ("Subject", "#3"),
        ("Workflow", "review"),
        ("State", "write"),
        ("Worktree", "worktrees/flow-3"),
        ("Journal", "runs/flow-3"),
    ] {
        assert!(
            texts
                .iter()
                .any(|text| text.contains(name) && text.contains(value)),
            "{name}: {texts:?}"
        );
    }

    // A run with no pull request has no line for it.
    assert!(!texts.iter().any(|text| text.contains("Pull request")));
    Ok(())
}

/// The question waits above the dock: folded, it still says what it asks, and the answer half written is there again as
/// it unfolds, after another run too.
#[test]
fn a_question_folded_keeps_the_answer_half_written() -> Result<(), String> {
    for width in [WIDE, COMPACT] {
        let mut app = scene(
            width,
            &empty(),
            SceneProps {
                then: vec![runs()],
                ..props()
            },
        )?;
        let before = bounds(&app, "id:dock")?.size.height;

        app.type_text("id:words-0", "On the di")?;
        app.press("role:button[Where does the token stay?]")?;
        app.wait_for_gone("id:words-0", nsh_testing::WAIT)?;
        assert!(app.shows("Where does the token stay?"), "{width}");
        assert!(bounds(&app, "id:dock")?.size.height > before, "{width}");

        if width == WIDE {
            app.press(OTHER)?;
            app.wait_for("id:open >> text:/^write, at work,/")?;
            app.press("label:flow-3, Asks you a question")?;
            app.press("label:Change the runs")?;
            app.wait_for("id:question")?;
            assert!(
                !app.screen().matches("id:words-0")?,
                "folded, as it was left"
            );
        }

        app.press("role:button[Where does the token stay?]")?;
        app.wait_for("id:words-0")?;
        assert_eq!(app.screen().input_text("id:words-0")?, Some("On the di"));
    }

    Ok(())
}

/// The column scrolls to the rest of it then, and nowhere else.
#[test]
fn the_dock_keeps_a_height_in_a_low_window() -> Result<(), String> {
    let mut app = opened(COMPACT, &empty())?;

    app.set_viewport(size(px(COMPACT), px(320.0)))?;
    assert_eq!(bounds(&app, "id:dock")?.size.height, px(240.0));

    let top = bounds(&app, "id:dock")?.top();

    app.wheel(
        "id:open >> text:/^Asks you a question,/",
        point(px(0.0), px(120.0)),
    )?;
    assert_eq!(bounds(&app, "id:dock")?.top(), top - px(120.0));
    Ok(())
}

/// A press twice at one place of a tab, as a finger does, is never on a cross: none is in a tab, no tab moves as
/// another one shows, and the one cross of the row is out of them, with all that a finger reaches of it.
#[test]
fn a_tab_pressed_twice_closes_nothing() -> Result<(), String> {
    for (idiom, width) in [
        (Idiom::Phone, 390.0),
        (Idiom::Phone, COMPACT),
        (Idiom::Phone, WIDE),
        (Idiom::Desktop, WIDE),
    ] {
        let mut config = config(width, props());

        config.environment.idiom = idiom;

        let mut app = Headless::start(config).map_err(|why| why.to_string())?;

        app.wait_for("label:flow-3, Asks you a question")?;
        app.press("label:flow-3, Asks you a question")?;
        app.wait_for("id:dock")?;

        let laid_out = |app: &Headless| -> Result<Vec<Bounds<Points>>, String> {
            let tabs = Panel::SHOWN.iter();

            tabs.map(|panel| bounds(app, &tab(panel.name()))).collect()
        };
        let before = laid_out(&app)?;

        for (panel, at) in Panel::SHOWN.iter().zip(&before) {
            for part in [0.3, 0.5, 0.7] {
                let on = point(at.size.width * part, at.size.height / 2.0);

                for _ in 0..2 {
                    app.press_at(&tab(panel.name()), on)?;
                    assert!(app.screen().selected(&tab(panel.name()))?);
                }

                let now = laid_out(&app)?;
                let sizes = |tabs: &[Bounds<Points>]| -> Vec<_> {
                    tabs.iter().map(|tab| tab.size).collect()
                };

                assert_eq!(sizes(&now), sizes(&before), "{idiom:?} {width}: {panel:?}");

                let row = bounds(&app, "role:tablist >> nth=0")?;

                for nth in 0..app.screen().count("role:button[Close]")? {
                    let cross = bounds(&app, &format!("role:button[Close] >> nth={nth}"))?;
                    let reach = (44.0 - cross.size.width.0) / 2.0;

                    assert!(cross.right() <= row.right() && reach < 8.0, "{cross:?}");
                }
            }
        }

        // The name of a tab is its own, and its group has one cross.
        for panel in Panel::SHOWN {
            let name = app.screen().match_texts(&tab(panel.name()))?;

            assert_eq!(name, [panel.name()], "{idiom:?} {width}");
        }
    }

    Ok(())
}

/// The cross of a group closes the panel in front, then the next one: the keys stay on it, until the group has none.
#[test]
fn a_panel_closed_with_the_keyboard_leaves_the_keys_on_the_next_cross() -> Result<(), String> {
    // The cross of the story, from the last stop of the keys: the lines come after it, one more where the groups show.
    for (width, back) in [(WIDE, 4), (COMPACT, 3)] {
        let mut app = opened(width, &empty())?;

        app.press(&tab("Story"))?;

        for _ in 0..back {
            app.press_key("shift+tab")?;
        }

        app.press_key("enter")?;
        assert!(!app.screen().matches(&tab("Story"))?, "{width}");

        // Each of the others comes in front in its turn, and its cross has the keys.
        let left = app.screen().count("role:tab[Changes]")?
            + app.screen().count("role:tab[Findings]")?
            + app.screen().count("role:tab[Details]")?;

        assert_eq!(left, 3, "{width}");

        for _ in 0..3 {
            app.press_key("enter")?;
        }

        assert_eq!(rows(&app)?, [["Map"]], "{width}");
        assert!(!app.screen().matches("role:menu")?);

        // The group is gone, or its last panel stays: the button that opens them again has the keys.
        app.press_key("enter")?;
        app.wait_for("role:menu")?;
    }

    Ok(())
}

#[test]
fn a_map_pulled_high_gives_way_to_a_lower_window() -> Result<(), String> {
    let storage = empty();
    let mut app = opened(WIDE, &storage)?;

    // Folded, the question leaves its room to the dock.
    app.press("role:button[Where does the token stay?]")?;
    app.wait_for_gone("id:words-0", nsh_testing::WAIT)?;

    let high = bounds(&app, "id:dock")?.size.height.0;

    pull_line(&mut app, 250.0)?;
    assert_eq!(map_height(&app)?, 551.0);

    let kept = storage.entries();

    for height in [800.0, 700.0, 620.0] {
        app.set_viewport(size(px(WIDE), px(height)))?;

        let dock = bounds(&app, "id:dock")?;
        let story = bounds(&app, &tab("Story"))?;

        assert!(dock.bottom() <= px(height), "{height}: {dock:?}");
        assert!(
            story.top() <= dock.bottom() - LAST,
            "{height}: {story:?} in {dock:?}"
        );

        // The line is still on the edge that it moves.
        let line = bounds(&app, "role:splitter[Resize the panels]")?;

        assert!((line.center().y - story.top()).0.abs() < 12.0, "{height}");
    }

    assert_eq!(storage.entries(), kept, "a window writes nothing");

    // The next UI opens in the low window: what is kept does not push the other panels out of it.
    let mut next = config(WIDE, props());

    next.viewport = size(px(WIDE), px(620.0));
    next.storage = Some(storage.clone());

    let mut next = Headless::start(next).map_err(|why| why.to_string())?;

    next.wait_for("id:dock")?;
    next.press("role:button[Where does the token stay?]")?;
    next.wait_for_gone("id:words-0", nsh_testing::WAIT)?;
    assert!(bounds(&next, "id:dock")?.bottom() <= px(620.0));
    assert!(bounds(&next, &tab("Story"))?.top() <= px(620.0) - LAST);

    // Another panel in front, in the low window: the height chosen stays the one kept.
    app.press(&tab("Details"))?;
    app.set_viewport(size(px(WIDE), px(HIGH)))?;
    assert_eq!(bounds(&app, "id:dock")?.size.height.0, high);
    app.press(&tab("Story"))?;
    assert_eq!(map_height(&app)?, 551.0);
    Ok(())
}

/// A line pulled gives every group the size that it has then, the last one too, which has more in a higher window.
#[test]
fn a_panel_pulled_below_the_last_one_shares_what_it_has_now() -> Result<(), String> {
    let mut app = opened(WIDE, &empty())?;

    app.press("role:button[Where does the token stay?]")?;
    app.wait_for_gone("id:words-0", nsh_testing::WAIT)?;
    app.set_viewport(size(px(WIDE), px(520.0)))?;
    pull_line(&mut app, -30.0)?;
    app.set_viewport(size(px(WIDE), px(1100.0)))?;

    let dock = bounds(&app, "id:dock")?;

    pull(
        &mut app,
        "Findings",
        point(dock.center().x, dock.bottom() - px(12.0)),
    )?;

    let story = bounds(&app, &tab("Story"))?.top();
    let findings = bounds(&app, &tab("Findings"))?.top();
    let (above, below) = (findings - story, dock.bottom() - findings);

    assert!(
        above > px(200.0) && (above - below).abs() < px(20.0),
        "{above:?} {below:?}"
    );
    Ok(())
}

/// Two columns below the map, whose lines the user pulled, are lower with the window too.
#[test]
fn columns_below_the_map_give_way_to_a_lower_window() -> Result<(), String> {
    let mut app = opened(WIDE, &empty())?;

    app.press("role:button[Where does the token stay?]")?;
    app.wait_for_gone("id:words-0", nsh_testing::WAIT)?;
    app.set_viewport(size(px(WIDE), px(1100.0)))?;

    let dock = bounds(&app, "id:dock")?;
    let quarter = dock.size.width / 4.0;

    for (name, to) in [
        (
            "Findings",
            point(dock.right() - px(12.0), dock.bottom() - px(150.0)),
        ),
        (
            "Details",
            point(dock.right() - quarter, dock.bottom() - px(12.0)),
        ),
        (
            "Changes",
            point(dock.left() + quarter, dock.bottom() - px(12.0)),
        ),
    ] {
        pull(&mut app, name, to)?;
    }

    assert_eq!(
        rows(&app)?,
        [
            vec!["Map"],
            vec!["Story", "Findings"],
            vec!["Changes", "Details"]
        ]
    );

    // The line above the changes, down.
    let changes = bounds(&app, &tab("Changes"))?.top();
    let line = (0..app.screen().count("role:splitter[Resize the panels]")?)
        .map(|nth| format!("role:splitter[Resize the panels] >> nth={nth}"))
        .find(|line| {
            bounds(&app, line).is_ok_and(|at| {
                at.left() < dock.center().x
                    && at.size.width > at.size.height
                    && (at.center().y - changes).0.abs() < 12.0
            })
        })
        .ok_or("no line above the changes")?;

    app.drag(&line, point(px(0.0), px(150.0)), DragOptions::default())?;
    assert!(bounds(&app, &tab("Changes"))?.top() > changes + px(140.0));

    for height in [800.0, 640.0] {
        app.set_viewport(size(px(WIDE), px(height)))?;

        let low = bounds(&app, "id:dock")?;
        let changes = bounds(&app, &tab("Changes"))?.top();

        assert!(low.bottom() <= px(height), "{height}: {low:?}");
        assert!(
            changes <= low.bottom() - px(60.0),
            "{height}: {changes:?} in {low:?}"
        );
    }

    Ok(())
}

/// A question takes its place above the dock: the map gives way to it, and has its height again as it folds.
#[test]
fn a_map_pulled_high_gives_way_to_a_question() -> Result<(), String> {
    let title = "role:button[Where does the token stay?]";
    let storage = empty();
    let mut app = opened(WIDE, &storage)?;

    app.set_viewport(size(px(WIDE), px(800.0)))?;
    app.press(title)?;
    app.wait_for_gone("id:words-0", nsh_testing::WAIT)?;
    pull_line(&mut app, 400.0)?;

    let chosen = map_height(&app)?;

    app.press(title)?;
    app.wait_for("id:words-0")?;

    let dock = bounds(&app, "id:dock")?;

    assert!(map_height(&app)? < chosen);
    assert!(bounds(&app, &tab("Story"))?.top() <= dock.bottom() - LAST);
    app.press(title)?;
    app.wait_for_gone("id:words-0", nsh_testing::WAIT)?;
    assert_eq!(map_height(&app)?, chosen);
    Ok(())
}

/// A patch grows past the lines that open folded while the user reads it, and a text of a point past its characters:
/// the dock draws both again, in its other form, and they are still open.
#[test]
fn what_grew_long_under_the_user_stays_open_in_the_other_form() -> Result<(), String> {
    let branch = |added: u32| {
        let mut changes = changes();

        changes.files = vec![file(
            "added.rs",
            FileChange::Added,
            added,
            0,
            Some(adding("added.rs", added)),
        )];
        changes
    };
    let mut app = scene(
        WIDE,
        &empty(),
        SceneProps {
            then: vec![runs(); 9],
            branch: vec![branch(390), branch(430)],
            ..props()
        },
    )?;

    app.press(&tab("Changes"))?;
    app.wait_for("text:+390")?;
    app.press("label:Change the runs")?;
    app.wait_for("text:+430")?;

    for width in [COMPACT, WIDE] {
        app.set_viewport(size(px(width), px(HIGH)))?;
        app.press(&tab("Changes"))?;
        assert!(app.shows("line 2"), "{width}");
        assert!(!app.shows("+430: press to show it."), "{width}");
    }

    Ok(())
}
