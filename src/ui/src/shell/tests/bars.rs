//! The first lines of the columns, which are the title bar of the window: in a page, and in a window whose buttons are
//! over them.

use nsh_core::desktop::{DesktopCommand, OpenWindow, TitleBarStyle, WindowEvent};
use nsh_core::platform::{Idiom, Os};
use nsh_core::{Command, Edges, EventKind, EventPayload, NodeId};
use nsh_engine::{EngineConfig, Root};

use super::*;

/// How high the bar of a column is, with a pointer: a field, and the space above it and below it.
const HIGH: f32 = 52.0;

/// How wide the buttons of the window are in these tests.
const BUTTONS: f32 = 90.0;

/// The mark of flow, above the repository of the same name.
const MARK: &str = "id:side >> text:flow >> nth=0";

/// A run of the list.
const OF_LIST: &str = "label:flow-2, write, at work";

/// Where the buttons of a window are, over its content.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Buttons {
    /// Nowhere: a page in a browser.
    Nowhere,
    Left,
    Right,
}

/// The window that `app` opened, and its view.
fn window(app: &Headless) -> Result<(NodeId, OpenWindow), String> {
    (app.screen().commands().iter())
        .find_map(|(id, command)| match command {
            Command::Desktop(command) => match command.as_ref() {
                DesktopCommand::OpenWindow(window) => Some((*id, window.as_ref().clone())),
                _ => None,
            },
            _ => None,
        })
        .ok_or_else(|| "no window".to_owned())
}

/// The shell with a run open, in a window `width` wide whose buttons are `at`.
fn opened_with(at: Buttons, width: f32) -> Result<Headless, String> {
    let mut config = config(
        width,
        SceneProps {
            runs: runs(),
            detail: Some(detail_of(Status::Working, Vec::new())),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    if at != Buttons::Nowhere {
        config.environment.os = Os::Linux;
    }

    let mut app = Headless::start(config).map_err(|why| why.to_string())?;
    let first = if width < 600.0 {
        OF_LIST
    } else {
        "role:button[Stop]"
    };

    app.wait_for(first)?;

    if at != Buttons::Nowhere {
        // The headless engine has no buttons over a window: this says where they are, as a platform does.
        let wide = |side| px(if at == side { BUTTONS } else { 0.0 });
        let area = Edges {
            top: px(HIGH),
            left: wide(Buttons::Left),
            right: wide(Buttons::Right),
            bottom: px(0.0),
        };

        app.engine().control().dispatch_event(
            window(&app)?.0,
            EventKind::Window,
            EventPayload::Window(Box::new(WindowEvent::TitleBar(area))),
        );
        // The bar at their edge steps aside.
        let (at_edge, width) = match at {
            Buttons::Left if width >= 900.0 => (MARK, px(width)),
            Buttons::Right if width >= 600.0 => ("role:button[Stop]", px(width)),
            _ => ("label:Find a run", px(width)),
        };

        app.wait_until("the bar past the buttons", WAIT, |screen| {
            screen.layout(at_edge).ok().flatten().is_some_and(|part| {
                part.bounds.left() >= area.left && part.bounds.right() <= width - area.right
            })
        })?;
    }

    Ok(app)
}

/// Whether nothing that shows is under the buttons of a window `width` wide, which are `at`: every text, button and
/// field.
fn is_clear(app: &Headless, at: Buttons, width: f32) -> Result<(), String> {
    let left = if at == Buttons::Left {
        0.0
    } else {
        width - BUTTONS
    };
    let buttons = Bounds::new(point(px(left), px(0.0)), size(px(BUTTONS), px(HIGH)));

    for part in [
        "id:side >> text:flow",
        "label:Find a run",
        "role:button[Menu]",
        "role:button[Runs]",
        "role:button[Panels]",
        "role:button[Stop]",
        "text:4thlabs/flow #3, workflow review",
        "text:Workflows",
    ] {
        for nth in 0..app.screen().count(part)? {
            let found = app.screen().layout(&format!("{part} >> nth={nth}"))?;
            let bounds = found.ok_or(part)?.bounds;

            if bounds.size.width > px(0.0) && bounds.intersects(&buttons) {
                return Err(format!("{part} is at {bounds:?}, {at:?}, {width}"));
            }
        }
    }

    Ok(())
}

#[test]
fn nothing_is_under_the_buttons_of_the_window() -> Result<(), String> {
    for at in [Buttons::Left, Buttons::Right] {
        for width in [WIDE, 900.0, 700.0, 480.0] {
            let mut app = opened_with(at, width)?;

            is_clear(&app, at, width)?;

            // What takes the place of the runs, or of the open run: the run alone, the side bar, the page of a section.
            if width < 600.0 {
                app.press("label:flow-3, write, at work")?;
                app.wait_for("role:button[Stop]")?;
                is_clear(&app, at, width)?;
                app.press("role:button[Runs]")?;
            }

            if width < 900.0 {
                app.press("role:button[Menu]")?;
                app.wait_for("role:tab[Workflows]")?;
                is_clear(&app, at, width)?;
            }

            app.press("role:tab[Workflows]")?;
            app.wait_for("id:open >> text:Workflows")?;
            is_clear(&app, at, width)?;
        }
    }

    Ok(())
}

/// The middle of the view `part`, down the window.
fn axis(app: &Headless, part: &str) -> Result<f32, String> {
    Ok(app.screen().layout(part)?.ok_or(part)?.bounds.center().y.0)
}

#[test]
fn the_first_lines_of_the_columns_are_on_one_axis_in_a_page_and_in_a_window() -> Result<(), String>
{
    let middle = HIGH / 2.0;

    for at in [Buttons::Nowhere, Buttons::Left, Buttons::Right] {
        let three = opened_with(at, WIDE)?;
        let two = opened_with(at, 700.0)?;
        let place = "text:4thlabs/flow #3, workflow review";

        for (app, parts) in [
            (
                &three,
                vec![MARK, "label:Find a run", place, "role:button[Stop]"],
            ),
            (
                &two,
                vec![
                    "role:button[Menu]",
                    "role:button[Panels]",
                    "role:button[Stop]",
                ],
            ),
        ] {
            for part in parts {
                let found = axis(app, part)?;

                assert!((found - middle).abs() <= 0.5, "{part}: {found}, {at:?}");
            }
        }
    }

    Ok(())
}

#[test]
fn the_first_lines_stay_as_their_columns_scroll() -> Result<(), String> {
    let mut app = opened_with(Buttons::Nowhere, WIDE)?;

    app.set_viewport(size(px(WIDE), px(260.0)))?;

    for (stays, moves) in [
        (MARK, "role:tab[Settings]"),
        ("label:Find a run", OF_LIST),
        ("role:button[Stop]", "role:tab[Map]"),
    ] {
        let (line, part) = (axis(&app, stays)?, axis(&app, moves)?);

        app.wheel(moves, point(px(0.0), px(40.0)))?;
        assert_eq!(axis(&app, stays)?, line, "{stays}");
        assert!(axis(&app, moves)? < part, "{moves}");
    }

    Ok(())
}

#[test]
fn the_window_hides_the_bar_of_the_system_and_keeps_the_title_of_the_app() -> Result<(), String> {
    let mut config = EngineConfig::new(Root::of::<crate::App>());

    config.viewport = size(px(WIDE), px(960.0));
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;

    let mut app = Headless::start(config).map_err(|why| why.to_string())?;

    app.wait_for("label:The token")?;

    let opened = window(&app)?.1.options.attributes;
    let bar = opened.title_bar.ok_or("no title bar")?;

    assert_eq!(bar.style, TitleBarStyle::Hidden);
    assert_eq!(bar.height, Some(px(HIGH)));
    // A window with none has the one that the app was given.
    assert_eq!(opened.title.unwrap_or_default(), "");
    Ok(())
}
