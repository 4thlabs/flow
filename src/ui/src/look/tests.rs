//! What the styles give on a screen, for a pointer and for a finger.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use flow_api::{Parallel, Run, Status, Theme, WorkflowSummary};
use nsh_core::element::NoEvent;
use nsh_core::geometry::{Bounds, px, size};
use nsh_core::platform::Idiom;
use nsh_core::prelude::*;
use nsh_core::{
    EdgeInsets, FontFeatureSettings, MountBatch, MountItem, NodeId, PointerEvents, Points,
    ViewProps, ViewStyle,
};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root_with};

use super::AS_WRITTEN;
use crate::scene::{SceneProps, Zoom, changes, config, packed, run, runs, says, shown, workflow};
use crate::store::Feed;

/// A page in a browser, with a mouse or on a phone.
const DEVICES: [Idiom; 2] = [Idiom::Desktop, Idiom::Phone];

/// The height that a finger reaches.
const FINGER: f32 = 44.0;

/// What the engine gave the platform for each view since it is looked at: its style, and its props.
#[derive(Debug, Default)]
struct Given {
    styles: HashMap<NodeId, ViewStyle>,
    props: HashMap<NodeId, ViewProps>,
}

impl Given {
    /// Keeps what `batch` gives, over what was given before it.
    fn keep(&mut self, batch: &MountBatch) {
        for item in &batch.items {
            match item {
                MountItem::ViewStyle { id, style } => {
                    self.styles.insert(*id, (**style).clone());
                }
                MountItem::ViewProps { id, props } => {
                    self.props.insert(*id, (**props).clone());
                }
                _ => {}
            }
        }
    }
}

/// The width of a desktop.
const WIDE: f32 = 1440.0;

/// The scene of `props` on a page of `idiom`, `width` points wide, and what the engine gives for it.
fn watched(
    idiom: Idiom,
    width: f32,
    props: SceneProps,
) -> Result<(Headless, Arc<Mutex<Given>>), String> {
    let mut config = config(width, props);

    config.environment.idiom = idiom;

    let mut app = Headless::start(config).map_err(|why| why.to_string())?;
    let given = Arc::new(Mutex::new(Given::default()));
    let kept = Arc::clone(&given);

    app.observe(move |_, batch| kept.lock().expect("no panic with them").keep(batch));
    Ok((app, given))
}

/// The shell, drawn in `theme` on a page of `idiom`, and what the engine gives for it.
fn shell(theme: Theme, idiom: Idiom) -> Result<(Headless, Arc<Mutex<Given>>), String> {
    watched(
        idiom,
        WIDE,
        SceneProps {
            theme,
            ..SceneProps::default()
        },
    )
}

/// The settings of flow, drawn in `theme` on a page of `idiom`, and what the engine gave for them.
fn settings(theme: Theme, idiom: Idiom) -> Result<(Headless, Arc<Mutex<Given>>), String> {
    let (mut app, given) = shell(theme, idiom)?;

    app.wait_for("role:tab[Settings]")?;
    app.press("role:tab[Settings]")?;
    app.wait_for("role:button[Forget the token]")?;
    Ok((app, given))
}

/// The bounds of the view `selector`.
fn bounds(app: &Headless, selector: &str) -> Result<Bounds<Points>, String> {
    let layout = app.screen().layout(selector)?;

    Ok(layout.ok_or_else(|| format!("no {selector}"))?.bounds)
}

/// The views as large as the view `selector`, at its place: the view itself, and those that only hold it.
fn views(app: &Headless, selector: &str) -> Result<Vec<NodeId>, String> {
    let bounds = bounds(app, selector)?;
    let nodes = app.screen().layout_nodes().into_iter();

    Ok(nodes
        .filter(|node| node.bounds == bounds)
        .map(|node| node.id)
        .collect())
}

#[test]
fn a_button_and_a_field_are_higher_for_a_finger() -> Result<(), String> {
    for (idiom, button, field) in [(Idiom::Desktop, 28.0, 32.0), (Idiom::Phone, 40.0, 46.0)] {
        let (mut app, _) = shell(Theme::default(), idiom)?;

        app.wait_for("label:Find a run")?;
        assert_eq!(bounds(&app, "role:button[New run]")?.size.height.0, button);
        assert_eq!(bounds(&app, "label:Find a run")?.size.height.0, field);
    }

    Ok(())
}

#[test]
fn a_finger_reaches_44_points_of_a_button_and_a_mouse_its_edge() -> Result<(), String> {
    for idiom in DEVICES {
        let button = "role:button[Forget the token]";
        let (app, given) = settings(Theme::default(), idiom)?;
        let height = bounds(&app, button)?.size.height.0;
        let given = given.lock().expect("no panic with them");
        let slops: Vec<EdgeInsets> = views(&app, button)?
            .iter()
            .filter_map(|id| given.props.get(id))
            .map(|props| props.hit_slop)
            .filter(|slop| *slop != EdgeInsets::default())
            .collect();

        match idiom {
            Idiom::Desktop => assert_eq!(slops, []),
            _ => {
                let [slop] = slops[..] else {
                    return Err(format!("the slops of a button: {slops:?}"));
                };

                assert_eq!(height + slop.top.0 + slop.bottom.0, FINGER);
            }
        }
    }

    Ok(())
}

/// The colours of a button, `0xRRGGBBAA`.
#[derive(Debug, PartialEq)]
struct Drawn {
    /// Those of its glass, from its top to its bottom.
    glass: Vec<u32>,
    edge: u32,
    light: u32,
    label: u32,
}

/// The colours of the button `name`, whose style is in `given`.
fn drawn(app: &Headless, given: &Mutex<Given>, name: &str) -> Result<Drawn, String> {
    let button = format!("role:button[{name}]");
    let views = views(app, &button)?;
    let given = given.lock().expect("no panic with them");
    let style = app.screen().view_style(&button)?.ok_or("no button")?;
    let effects = views
        .iter()
        .filter_map(|id| given.styles.get(id)?.effects.as_ref())
        .find(|effects| !effects.background_images.is_empty())
        .ok_or_else(|| format!("no glass on {name}"))?;

    Ok(Drawn {
        glass: effects.background_images[0]
            .stops
            .iter()
            .map(|stop| stop.color.0)
            .collect(),
        edge: style.border_colors[0],
        light: effects.box_shadows[0].color.0,
        label: app.screen().span_style(&format!("text:{name}"))?.color.0,
    })
}

#[test]
fn another_theme_changes_every_colour_of_a_button() -> Result<(), String> {
    let other = Theme {
        ground: "#f7f3e8".parse().expect("a colour"),
        well: "#d9d2c0".parse().expect("a colour"),
        text: "#1c2b4a".parse().expect("a colour"),
        working: "#a3470c".parse().expect("a colour"),
        ..Theme::default()
    };
    let mut drawings = Vec::new();

    for theme in [Theme::default(), other] {
        let (mut app, given) = settings(theme, Idiom::Desktop)?;
        let quiet = drawn(&app, &given, "Forget the token")?;

        assert_eq!(quiet.label, packed(theme.text));
        // Under the pointer, its style is given again.
        app.hover("role:button[New run]")?;

        let action = drawn(&app, &given, "New run")?;

        assert_eq!(action.label, packed(theme.ground));
        drawings.push((quiet, action));
    }

    let [(quiet, action), (other_quiet, other_action)] = &drawings[..] else {
        return Err("two themes".to_owned());
    };

    for (one, other) in [(quiet, other_quiet), (action, other_action)] {
        assert_eq!(one.glass.len(), 2);
        assert!(one.glass.iter().zip(&other.glass).all(|(a, b)| a != b));
        assert_ne!(one.edge, other.edge);
        assert_ne!(one.light, other.light);
    }

    Ok(())
}

/// A workflow that flow lists, which it refuses for `refused`, if any.
fn listed(name: &str, refused: Option<&str>) -> WorkflowSummary {
    WorkflowSummary {
        name: name.to_owned(),
        description: None,
        refused: refused.map(str::to_owned),
        figures: None,
    }
}

/// The page that starts a run, on a flow that lists two workflows, `wrong` being one that it refuses, and has two runs
/// in `repo` and one elsewhere, and what the engine gave for it.
fn new_run(idiom: Idiom, width: f32, repo: &str) -> Result<(Headless, Arc<Mutex<Given>>), String> {
    let in_repo = |name: &str, repo: &str| Run {
        repo: repo.to_owned(),
        ..run(name, "#1", Status::Queued)
    };

    let (mut app, given) = watched(
        idiom,
        width,
        SceneProps {
            runs: vec![
                in_repo("one-1", repo),
                in_repo("two-1", repo),
                in_repo("three-1", "other/zebra"),
            ],
            listed: Some(vec![
                listed("review", None),
                listed("wrong", Some("a state is missing")),
            ]),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    )?;

    if width < 900.0 {
        app.wait_for("role:button[Menu]")?;
        app.press("role:button[Menu]")?;
    }

    app.wait_for("role:button[New run]")?;
    app.press("role:button[New run]")?;
    app.wait_for("role:radio[review]")?;
    Ok((app, given))
}

#[test]
fn an_action_that_takes_no_press_is_dimmed_on_the_glass_of_the_others() -> Result<(), String> {
    let theme = Theme::default();
    let (mut app, given) = new_run(Idiom::Desktop, WIDE, "acme/web")?;
    let off = drawn(&app, &given, "Start the run")?;
    let style = app.screen().view_style("role:button[Start the run]")?;

    assert_eq!(style.ok_or("no button")?.opacity, 0.5);
    assert_eq!(off.label, packed(theme.quiet));

    app.press("role:combobox[Repository]")?;
    app.wait_for("role:option[acme/web]")?;
    app.press("role:option[acme/web]")?;
    app.type_text("label:Issue or short name", "#12")?;
    app.press("role:radio[review]")?;

    let on = drawn(&app, &given, "Start the run")?;
    let style = app.screen().view_style("role:button[Start the run]")?;

    assert_eq!(style.ok_or("no button")?.opacity, 1.0);
    assert_eq!(on.label, packed(theme.ground));
    assert_ne!(on.glass, off.glass);
    Ok(())
}

#[test]
fn a_ring_shows_where_the_keyboard_is_on_each_ground() -> Result<(), String> {
    let theme = Theme::default();
    let (mut app, _) = settings(theme, Idiom::Desktop)?;

    // Tab goes to New run, to the menu, to the repositories, then to the page. On a ground of `working`, an edge of it
    // would not show.
    for (tabs, button, edge) in [
        (1, "role:button[New run]", theme.text),
        (3, "role:button[Forget the token]", theme.working),
    ] {
        for _ in 0..tabs {
            app.press_key("tab")?;
        }

        let style = app.screen().view_style(button)?.ok_or("no button")?;

        assert_eq!(style.border_colors, [packed(edge); 4], "{button}");
    }

    Ok(())
}

/// The grounds of the views within the view `selector`, itself included, that are `side` points wide and high, or of
/// any size with none.
fn grounds(
    app: &Headless,
    given: &Mutex<Given>,
    selector: &str,
    side: Option<f32>,
) -> Result<Vec<u32>, String> {
    let around = bounds(app, selector)?;
    let given = given.lock().expect("no panic with them");

    Ok(app
        .screen()
        .layout_nodes()
        .iter()
        .filter(|node| around.contains(&node.bounds.center()))
        .filter(|node| side.is_none_or(|side| node.bounds.size == size(px(side), px(side))))
        .filter_map(|node| Some(given.styles.get(&node.id)?.background_color.0))
        .collect())
}

#[test]
fn the_ring_of_the_option_checked_is_filled() -> Result<(), String> {
    let working = packed(Theme::default().working);
    let option = "role:radio[review]";

    for (idiom, ring) in [(Idiom::Desktop, 16.0), (Idiom::Phone, 22.0)] {
        let (mut app, given) = new_run(idiom, WIDE, "acme/web")?;

        assert!(!grounds(&app, &given, option, Some(ring))?.contains(&working));
        app.press(option)?;
        assert!(grounds(&app, &given, option, Some(ring))?.contains(&working));
    }

    Ok(())
}

#[test]
fn a_long_name_of_a_repository_stays_in_its_place() -> Result<(), String> {
    let repo = "an-organisation/a-repository-with-quite-a-long-name-of-its-own";
    let shown = "a-repository-with-quite-a-long-name-of-its-own";

    for (idiom, width) in [
        (Idiom::Desktop, WIDE),
        (Idiom::Desktop, 700.0),
        (Idiom::Phone, 390.0),
    ] {
        let (mut app, _) = new_run(idiom, width, repo)?;
        let within = |app: &Headless, text: &str, around: &str| -> Result<(), String> {
            let (text, around) = (bounds(app, text)?, bounds(app, around)?);

            assert!(
                text.origin.x >= around.origin.x && text.right() <= around.right(),
                "{width}: {text:?} in {around:?}"
            );
            Ok(())
        };
        let trigger = "role:combobox[Repository]";

        app.press(trigger)?;

        let item = format!("role:option[{repo}]");

        app.wait_for(&item)?;
        within(&app, &format!("text:{repo}"), &item)?;
        assert!(bounds(&app, &item)?.right() <= px(width));
        app.press(&item)?;
        within(&app, &format!("text:{repo}"), "role:combobox[Repository]")?;

        if width < 600.0 {
            app.wait_for("role:button[Menu]")?;
            app.press("role:button[Menu]")?;
        }

        let filter = format!("role:radio[{shown}]");

        app.wait_for(&filter)?;
        within(&app, &format!("text:{shown}"), &filter)?;

        within(&app, "text:2", &filter)?;
    }

    Ok(())
}

#[test]
fn the_keys_light_an_item_of_a_list_that_the_mouse_opened() -> Result<(), String> {
    let (mut app, given) = new_run(Idiom::Desktop, WIDE, "acme/web")?;
    let (item, lit) = ("role:option[acme/web]", packed(Theme::default().selected));

    app.press("role:combobox[Repository]")?;
    app.wait_for(item)?;
    assert!(!grounds(&app, &given, item, None)?.contains(&lit));
    app.press_key("down")?;
    assert!(grounds(&app, &given, item, None)?.contains(&lit));
    Ok(())
}

#[test]
fn a_row_of_a_file_is_as_high_as_a_finger_reaches() -> Result<(), String> {
    for (idiom, height) in [(Idiom::Desktop, 40.0), (Idiom::Phone, FINGER)] {
        let (mut app, _) = watched(
            idiom,
            WIDE,
            SceneProps {
                changes: vec![changes()],
                ..SceneProps::default()
            },
        )?;

        app.wait_for("id:files")?;

        let row = bounds(&app, "role:button[new.rs]")?;

        assert!(row.size.height.0 >= height, "{row:?}");
    }

    Ok(())
}

/// nsh takes them from its tokens: left to themselves, they are for a dark ground alone.
#[test]
fn a_quotation_a_table_and_a_list_follow_the_theme() -> Result<(), String> {
    let words = "> quoted\n\n| head |\n| --- |\n| cell |\n\n- item";
    let light = Theme {
        ground: "#ffffff".parse().expect("a colour"),
        panel: "#eeeeee".parse().expect("a colour"),
        text: "#111111".parse().expect("a colour"),
        quiet: "#555555".parse().expect("a colour"),
        ..Theme::default()
    };

    for theme in [Theme::default(), light] {
        let (mut app, given) = watched(
            Idiom::Desktop,
            WIDE,
            SceneProps {
                theme,
                detail: Some(shown(Status::Working, Vec::new())),
                story: Some(vec![says(1, "write", words)]),
                feed: Feed::Live,
                ..SceneProps::default()
            },
        )?;

        app.wait_for("text:item")?;

        // nsh draws a quotation in the ink of the text, a little see-through.
        let quoted = app.screen().span_style("text:quoted")?.color.0;

        assert_eq!(quoted >> 8, packed(theme.text) >> 8);
        assert_eq!(
            app.screen().span_style("text:•")?.color.0,
            packed(theme.quiet)
        );

        let head = bounds(&app, "text:head")?.center();
        let screen = app.screen().layout_nodes();
        let given = given.lock().expect("no panic with them");
        let grounds: Vec<u32> = screen
            .iter()
            .filter(|node| node.bounds.contains(&head))
            .filter_map(|node| Some(given.styles.get(&node.id)?.background_color.0))
            .collect();

        assert!(grounds.contains(&packed(theme.panel)), "{grounds:x?}");
    }

    Ok(())
}

/// How light a colour is, `0xRRGGBBAA`, by the sum of its parts.
fn lightness(colour: u32) -> u32 {
    let [red, green, blue, _] = colour.to_be_bytes();

    [red, green, blue].into_iter().map(u32::from).sum()
}

#[test]
fn a_button_is_lit_from_its_top_in_a_light_theme_too() -> Result<(), String> {
    let light = Theme {
        ground: "#ffffff".parse().expect("a colour"),
        well: "#eef0f4".parse().expect("a colour"),
        text: "#16181d".parse().expect("a colour"),
        working: "#1f6feb".parse().expect("a colour"),
        ..Theme::default()
    };

    for theme in [Theme::default(), light] {
        let (mut app, given) = settings(theme, Idiom::Desktop)?;
        let quiet = drawn(&app, &given, "Forget the token")?;

        // Under the pointer, its style is given again.
        app.hover("role:button[New run]")?;

        for button in [quiet, drawn(&app, &given, "New run")?] {
            let [top, .., bottom] = button.glass[..] else {
                return Err(format!("the glass of a button: {button:?}"));
            };

            assert!(lightness(top) > lightness(bottom), "{button:x?}");
            assert!(lightness(button.light) > lightness(bottom), "{button:x?}");
        }
    }

    Ok(())
}

#[test]
fn a_button_beside_a_field_keeps_its_height_at_the_middle_of_it() -> Result<(), String> {
    let status = Status::Paused {
        why: "the tests do not pass".to_owned(),
    };
    let (mut app, _) = watched(
        Idiom::Desktop,
        WIDE,
        SceneProps {
            detail: Some(shown(status, Vec::new())),
            ..SceneProps::default()
        },
    )?;

    app.wait_for("label:Words for its agent")?;

    let button = bounds(&app, "role:button[Send to its agent]")?;
    let field = bounds(&app, "label:Words for its agent")?;

    assert_eq!(button.size.height.0, 28.0);
    assert!(
        (button.center().y.0 - field.center().y.0).abs() <= 0.5,
        "{button:?} beside {field:?}"
    );
    Ok(())
}

#[test]
fn the_pointer_lights_the_name_of_a_tab_and_no_ground_of_the_open_one() -> Result<(), String> {
    let theme = Theme::default();
    let (mut app, _) = watched(
        Idiom::Desktop,
        WIDE,
        SceneProps {
            detail: Some(shown(Status::Working, Vec::new())),
            ..SceneProps::default()
        },
    )?;
    let ink = |app: &Headless, name: &str| -> Result<u32, String> {
        Ok(app.screen().span_style(&format!("text:{name}"))?.color.0)
    };
    let ground = |app: &Headless, name: &str| -> Result<u32, String> {
        let style = app.screen().view_style(&format!("role:tab[{name}]"))?;

        // The last two digits are how much of it shows.
        Ok(style.ok_or("no tab")?.background_color.unwrap_or(0) & 0xff)
    };

    app.wait_for("role:tab[Changes]")?;
    assert_eq!(ink(&app, "Changes")?, packed(theme.quiet));
    app.hover("role:tab[Changes]")?;
    assert_eq!(ink(&app, "Changes")?, packed(theme.text));
    assert!(ground(&app, "Changes")? > 0);
    app.hover("role:tab[Story]")?;
    assert_eq!(ink(&app, "Story")?, packed(theme.text));
    assert_eq!(ground(&app, "Story")?, 0);
    Ok(())
}

/// The fonts of a role, for a pointer and for a finger: their sizes, and their weight.
type Role = ((f32, f32), u16);

const TITLE: Role = ((20.0, 24.0), 600);
const HEADING: Role = ((17.0, 20.0), 600);
const SECTION: Role = ((12.0, 13.0), 600);
const NAME: Role = ((13.0, 15.0), 500);
const PLAIN: Role = ((13.0, 15.0), 400);
const NOTE: Role = ((12.0, 13.0), 400);

/// The scene with `flow-3` paused and open, which the other runs are beside.
fn open_run(idiom: Idiom) -> Result<(Headless, Arc<Mutex<Given>>), String> {
    let status = Status::Paused {
        why: "the tests -> nothing".to_owned(),
    };
    let mut detail = shown(status, Vec::new());

    detail.run.title = Some("From a -> b".to_owned());

    let (mut app, given) = watched(
        idiom,
        WIDE,
        SceneProps {
            runs: vec![detail.run.clone()],
            detail: Some(detail),
            story: Some(vec![says(1, "write", "Done -> ended.")]),
            parallel: Some(Parallel {
                count: 3,
                default: 3,
            }),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    )?;

    app.wait_for("text:Done -> ended.")?;
    Ok((app, given))
}

#[test]
fn each_text_has_the_size_and_the_weight_of_its_role() -> Result<(), String> {
    for (idiom, is_touch) in [(Idiom::Desktop, false), (Idiom::Phone, true)] {
        let (app, _) = open_run(idiom)?;

        for (text, ((pointer, finger), weight)) in [
            ("id:open >> text:From a -> b", TITLE),
            ("id:paused >> text:Paused", HEADING),
            ("text:Repositories", SECTION),
            ("text:Waits for you", SECTION),
            ("id:runs >> text:From a -> b", NAME),
            ("id:paused >> text:the tests -> nothing", PLAIN),
            ("text:Connection", PLAIN),
            ("id:runs >> text:flow-3", NOTE),
        ] {
            let style = app.screen().span_style(text)?;
            let size = if is_touch { finger } else { pointer };

            assert_eq!(
                (style.font_size.0, style.font_weight),
                (size, weight),
                "{text}"
            );
        }
    }

    Ok(())
}

/// Inter draws `->` as an arrow, in what the user wrote too.
#[test]
fn a_text_reads_as_it_was_written() -> Result<(), String> {
    let written = FontFeatureSettings::parse(AS_WRITTEN).expect("features in CSS");
    let (mut app, _) = open_run(Idiom::Desktop)?;

    for text in [
        "id:open >> text:From a -> b",
        "id:runs >> text:From a -> b",
        "id:paused >> text:the tests -> nothing",
        "text:Done -> ended.",
    ] {
        let style = app.screen().span_style(text)?;

        assert_eq!(style.font_feature_settings, written, "{text}");
    }

    // A refusal and the list of a choice are over the page.
    app.press("role:button[Restart its task]")?;
    app.wait_for("text:Dismiss")?;
    assert_eq!(
        app.screen()
            .span_style("text:Dismiss")?
            .font_feature_settings,
        written
    );

    let (mut app, _) = new_run(Idiom::Desktop, WIDE, "acme/web")?;

    app.press("role:combobox[Repository]")?;
    app.wait_for("text:Another repository")?;
    assert_eq!(
        app.screen()
            .span_style("text:Another repository")?
            .font_feature_settings,
        written
    );
    Ok(())
}

#[test]
fn what_the_side_bar_shows_starts_on_one_vertical() -> Result<(), String> {
    for idiom in DEVICES {
        let (app, _) = open_run(idiom)?;
        let start = |selector: &str| bounds(&app, selector).map(|bounds| bounds.origin.x.0);
        let first = start("role:tab[Runs] >> id:icon")?;

        // A repository is named as the mark, below it.
        for text in [
            "flow >> nth=0",
            "Repositories",
            "All",
            "Places",
            "Connection",
        ] {
            assert_eq!(start(&format!("id:side >> text:{text}"))?, first, "{text}");
        }
    }

    Ok(())
}

/// The ground that the button takes under the pointer is as wide as the button.
#[test]
fn the_way_to_another_column_stays_in_its_own_above_the_texts_of_it() -> Result<(), String> {
    for idiom in DEVICES {
        let (mut app, _) = watched(
            idiom,
            700.0,
            SceneProps {
                runs: vec![run("flow-3", "#3", Status::Asking)],
                feed: Feed::Live,
                ..SceneProps::default()
            },
        )?;
        let start =
            |app: &Headless, selector: &str| bounds(app, selector).map(|bounds| bounds.origin.x.0);

        app.wait_for("role:button[Menu]")?;
        assert!(start(&app, "role:button[Menu]")? >= 0.0);
        assert_eq!(
            start(&app, "text:Menu")?,
            start(&app, "text:Waits for you")?
        );

        app.press("role:button[Menu]")?;
        app.wait_for("role:button[Runs]")?;
        assert!(start(&app, "role:button[Runs]")? >= 0.0);
        assert_eq!(
            start(&app, "role:button[Runs] >> text:Runs")?,
            start(&app, "text:Repositories")?
        );
    }

    Ok(())
}

/// How high the title bar of a column is, with a pointer.
const BAR: f32 = 52.0;

/// Whether what is at `node` is the upright scroll bar of what scrolls in `column`, from below its title bar to its
/// end.
fn is_bar(node: Bounds<Points>, column: Bounds<Points>) -> bool {
    node.size.width == px(8.0)
        && node.top() == column.top() + px(BAR)
        && node.bottom() == column.bottom()
        && node.left() > column.left()
        && node.right() <= column.right()
}

/// Where the upright scroll bar of `column` ends, before the right edge of it.
fn bar(app: &Headless, column: &str) -> Result<f32, String> {
    let column = bounds(app, column)?;
    let nodes = app.screen().layout_nodes();
    let bar = nodes
        .iter()
        .find(|node| is_bar(node.bounds, column))
        .ok_or("no bar")?;

    Ok((column.right() - bar.bounds.right()).0)
}

/// nsh's handle takes the mouse on the last points of a column whose line the user pulls.
#[test]
fn the_bar_of_a_column_is_beside_the_handle_that_resizes_it() -> Result<(), String> {
    let (app, _) = open_run(Idiom::Desktop)?;

    for (column, handle) in [("id:side", "nth=0"), ("id:runs", "nth=1")] {
        let end = bar(&app, column)?;
        let handle = bounds(
            &app,
            &format!("role:splitter[Resize the columns] >> {handle}"),
        )?;
        let under = (bounds(&app, column)?.right() - handle.left()).0;

        assert!(
            under > 0.0 && end >= under,
            "{column}: {end}, {under} under"
        );
    }

    // No line is at the right of the open run.
    assert_eq!(bar(&app, "id:open")?, 0.0);
    Ok(())
}

#[test]
fn one_line_parts_the_runs_from_the_open_run() -> Result<(), String> {
    let (app, given) = open_run(Idiom::Desktop)?;
    let (runs, open) = (bounds(&app, "id:runs")?, bounds(&app, "id:open")?);

    // The handle draws the point between them, in `line`: the runs have no line of their own beside it.
    assert_eq!((open.origin.x - runs.right()).0, 1.0);

    let given = given.lock().expect("no panic with them");
    let drawn: Vec<u32> = app
        .screen()
        .layout_nodes()
        .iter()
        .filter(|node| node.bounds.left() == runs.right() && node.bounds.right() == open.left())
        .filter_map(|node| Some(given.styles.get(&node.id)?.background_color.0))
        .collect();

    assert!(drawn.contains(&packed(Theme::default().line)), "{drawn:x?}");

    let lined = app
        .screen()
        .layout_nodes()
        .iter()
        .filter(|node| node.bounds.right() == runs.right())
        .filter_map(|node| given.styles.get(&node.id))
        .filter(|style| style.borders.widths.right.0 > 0.0)
        .count();

    assert_eq!(lined, 0);
    Ok(())
}

/// A field that takes nothing, and one that does.
struct Fields;

impl Component for Fields {
    type Props = SceneProps;
    type Event = NoEvent;

    fn view(props: SceneProps, _: Scope<NoEvent>) -> impl IntoElement {
        super::dress(props.theme);

        view()
            .child(super::field().label("open"))
            .child(super::field().label("closed").disabled(true))
    }
}

#[test]
fn a_field_an_option_and_a_step_that_take_nothing_are_dimmed() -> Result<(), String> {
    let opacity = |app: &Headless, selector: &str| -> Result<f32, String> {
        Ok(app.screen().view_style(selector)?.ok_or("no view")?.opacity)
    };
    let mut config = EngineConfig::new(windowed_root_with::<Fields>(SceneProps::default));

    config.environment.idiom = Idiom::Desktop;

    let mut app = Headless::start(config).map_err(|why| why.to_string())?;

    app.wait_for("label:closed")?;
    assert_eq!(opacity(&app, "label:open")?, 1.0);
    assert_eq!(opacity(&app, "label:closed")?, 0.5);

    let (app, _) = new_run(Idiom::Desktop, WIDE, "acme/web")?;

    assert_eq!(opacity(&app, "role:radio[review]")?, 1.0);
    assert_eq!(opacity(&app, "role:radio[wrong]")?, 0.5);

    // No run at once: there is none to take away.
    let (mut app, _) = counted(Idiom::Desktop, 0)?;

    app.wait_for("role:button[One more run at once]")?;
    assert_eq!(opacity(&app, "role:button[One more run at once]")?, 1.0);
    assert_eq!(opacity(&app, "role:button[One run less at once]")?, 0.5);
    Ok(())
}

#[test]
fn the_edge_of_what_has_the_keys_is_in_working() -> Result<(), String> {
    let theme = Theme::default();
    let (mut app, _) = new_run(Idiom::Desktop, WIDE, "acme/web")?;
    let edge = |app: &Headless, selector: &str| -> Result<[u32; 4], String> {
        let style = app.screen().view_style(selector)?;

        Ok(style.ok_or("no view")?.border_colors)
    };
    let (field, choice) = ("label:Issue or short name", "role:combobox[Repository]");

    assert_eq!(edge(&app, field)?, [packed(theme.edge); 4]);
    app.type_text(field, "#12")?;
    assert_eq!(edge(&app, field)?, [packed(theme.working); 4]);

    // The keys go back to the choice, which is before the field.
    assert_eq!(edge(&app, choice)?, [packed(theme.edge); 4]);
    app.press_key("shift+tab")?;
    assert_eq!(edge(&app, choice)?, [packed(theme.working); 4]);
    Ok(())
}

/// The settings of a flow that takes `count` runs at once, and has a run that waits for the user.
fn counted(idiom: Idiom, count: u32) -> Result<(Headless, Arc<Mutex<Given>>), String> {
    let (mut app, given) = watched(
        idiom,
        WIDE,
        SceneProps {
            runs: vec![run("flow-3", "#3", Status::Asking)],
            parallel: Some(Parallel { count, default: 3 }),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    )?;

    app.wait_for("role:tab[Settings]")?;
    app.press("role:tab[Settings]")?;
    app.wait_for("id:count")?;
    Ok((app, given))
}

/// The system makes the texts larger, not their boxes.
#[test]
fn a_label_twice_as_large_stays_in_its_control() -> Result<(), String> {
    for idiom in DEVICES {
        let (mut app, _) = counted(idiom, 2)?;

        app.set_environment("larger texts", |env| env.font_scale = 2.0)?;

        for (label, around) in [
            ("text:New run", "role:button[New run]"),
            ("text:Forget the token", "role:button[Forget the token]"),
            ("text:Back to 3", "role:button[Back to 3]"),
            ("id:count", "id:stepper"),
            ("id:badge", "id:badge"),
        ] {
            let (label, around) = (bounds(&app, label)?, bounds(&app, around)?);

            assert!(
                label.top() >= around.top() && label.bottom() <= around.bottom(),
                "{label:?} in {around:?}"
            );
        }
    }

    Ok(())
}

/// On the narrowest phone what a setting says keeps the margin of the page, as its line does.
#[test]
fn what_a_setting_says_wraps_within_its_line() -> Result<(), String> {
    for idiom in DEVICES {
        let (mut app, _) = watched(
            idiom,
            360.0,
            SceneProps {
                parallel: Some(Parallel {
                    count: 2,
                    default: 3,
                }),
                feed: Feed::Live,
                ..SceneProps::default()
            },
        )?;

        app.wait_for("role:button[Menu]")?;
        app.press("role:button[Menu]")?;
        app.wait_for("role:tab[Settings]")?;
        app.press("role:tab[Settings]")?;
        app.wait_for("id:count")?;

        for said in [
            "How many runs work at the same time. The others wait in the queue.",
            "The page keeps it. Forget it, and the page asks for it again.",
        ] {
            let said = bounds(&app, &format!("text:{said}"))?;

            assert!(said.right().0 <= 360.0 - super::MARGIN, "{said:?}");
        }
    }

    Ok(())
}

#[test]
fn a_refusal_of_flow_stays_in_the_window() -> Result<(), String> {
    for (width, toast) in [(WIDE, 360.0), (400.0, 360.0), (360.0, 320.0)] {
        let status = Status::Paused {
            why: "the tests do not pass".to_owned(),
        };
        let (mut app, _) = watched(
            Idiom::Phone,
            width,
            SceneProps {
                detail: Some(shown(status, Vec::new())),
                feed: Feed::Live,
                ..SceneProps::default()
            },
        )?;

        if width < 600.0 {
            app.wait_for("role:button[flow-3, Paused: the tests do not pass]")?;
            app.press("role:button[flow-3, Paused: the tests do not pass]")?;
        }

        app.wait_for("role:button[Restart its task]")?;
        app.press("role:button[Restart its task]")?;
        app.wait_for("id:refusal")?;

        let refusal = bounds(&app, "id:refusal")?;

        assert_eq!(refusal.size.width.0, toast, "{width}");
        assert_eq!(refusal.right().0, width - super::TOP, "{width}");
    }

    Ok(())
}

/// The ring is around the station: its box is the one that the map laid out.
#[test]
fn a_ring_shows_the_station_that_the_keyboard_is_on() -> Result<(), String> {
    let (mut app, given) = watched(
        Idiom::Desktop,
        WIDE,
        SceneProps {
            alone: Some(workflow()),
            ..SceneProps::default()
        },
    )?;
    let plan = "role:button[plan]";
    let ring = |app: &Headless| -> Result<f32, String> {
        let views = views(app, plan)?;
        let given = given.lock().expect("no panic with them");

        Ok(views
            .iter()
            .filter_map(|id| Some(given.styles.get(id)?.outline.width.0))
            .fold(0.0, f32::max))
    };

    app.wait_for(plan)?;

    let before = bounds(&app, plan)?;

    assert_eq!(ring(&app)?, 0.0);
    app.press_key("tab")?;
    assert_eq!(ring(&app)?, 2.0);
    assert_eq!(bounds(&app, plan)?, before);
    Ok(())
}

/// A mouse with no wheel has nothing else to see the end of a long column. The headless engine lets no step reach a
/// view that has faded, so this reads what the bar takes.
#[test]
fn a_bar_that_has_faded_still_takes_the_mouse() -> Result<(), String> {
    let (mut app, given) = watched(
        Idiom::Desktop,
        WIDE,
        SceneProps {
            runs: runs(),
            ..SceneProps::default()
        },
    )?;

    app.wait_for("id:runs")?;
    app.set_viewport(size(px(WIDE), px(300.0)))?;

    let column = bounds(&app, "id:runs")?;
    let given = given.lock().expect("no panic with them");
    let bars: Vec<PointerEvents> = app
        .screen()
        .layout_nodes()
        .iter()
        .filter(|node| is_bar(node.bounds, column))
        .filter_map(|node| Some(given.props.get(&node.id)?.pointer_events))
        .collect();

    assert_eq!(bars, [PointerEvents::Auto]);
    Ok(())
}

/// A station is as small as the map, and a press as large as a finger.
#[test]
fn a_finger_reaches_44_points_of_a_station_of_a_small_map() -> Result<(), String> {
    for idiom in DEVICES {
        let (mut app, given) = watched(
            idiom,
            400.0,
            SceneProps {
                alone: Some(workflow()),
                ..SceneProps::default()
            },
        )?;
        let plan = "role:button[plan]";

        app.wait_for(plan)?;

        let zoom = Zoom::of(&mut app)?;
        let height = bounds(&app, plan)?.size.height.0;
        let given = given.lock().expect("no panic with them");
        let reached = views(&app, plan)?
            .iter()
            .filter_map(|id| given.props.get(id))
            .map(|props| height + props.hit_slop.top.0 + props.hit_slop.bottom.0)
            .fold(0.0, f32::max);
        let on_screen = reached * zoom.scale;

        assert!(zoom.scale < 1.0, "{}", zoom.scale);

        match idiom {
            Idiom::Desktop => assert!(reached == height, "{reached}"),
            _ => assert!((on_screen - FINGER).abs() < 0.5, "{on_screen}"),
        }
    }

    Ok(())
}
