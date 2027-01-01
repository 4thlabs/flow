//! What the styles give on a screen, for a pointer and for a finger.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use flow_api::Theme;
use nsh_core::geometry::Bounds;
use nsh_core::platform::Idiom;
use nsh_core::{EdgeInsets, MountBatch, MountItem, NodeId, Points, ViewProps, ViewStyle};
use nsh_testing::Headless;

use crate::scene::{SceneProps, config, packed};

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

/// The shell, drawn in `theme` on a page of `idiom`.
fn shell(theme: Theme, idiom: Idiom) -> Result<Headless, String> {
    let mut config = config(
        1440.0,
        SceneProps {
            theme,
            ..SceneProps::default()
        },
    );

    config.environment.idiom = idiom;

    Headless::start(config).map_err(|why| why.to_string())
}

/// The settings of flow, drawn in `theme` on a page of `idiom`, and what the engine gave for them.
fn settings(theme: Theme, idiom: Idiom) -> Result<(Headless, Arc<Mutex<Given>>), String> {
    let mut app = shell(theme, idiom)?;
    let given = Arc::new(Mutex::new(Given::default()));
    let kept = Arc::clone(&given);

    app.observe(move |_, batch| kept.lock().expect("no panic with them").keep(batch));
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
        let mut app = shell(Theme::default(), idiom)?;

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
