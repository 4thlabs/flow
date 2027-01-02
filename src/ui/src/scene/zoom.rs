//! The zoom of the map of a scene. The headless engine lays a scroll view out at its full size and leaves its zoom to
//! the platforms: this does what they do of the commands that the map gives, and of the gestures of the user.

use nsh_core::prelude::*;
use nsh_core::{Command, EventKind, EventPayload, KeyEvent, NodeId, PinchEvent, PinchPhase};
use nsh_testing::Headless;

/// Where the map of a scene is in its place, as a platform would show it.
pub(crate) struct Zoom {
    view: NodeId,
    /// How many moves the platform was asked for, which it gives back.
    applied: u32,
    pub(crate) scale: f32,
    offset: Point<Points>,
}

impl Zoom {
    /// The map of `app`, once it is where it was told to go.
    pub(crate) fn of(app: &mut Headless) -> Result<Self, String> {
        let mut zoom = Self {
            view: app.screen().id("id:map")?,
            applied: 0,
            scale: 1.0,
            offset: Point::default(),
        };

        zoom.follow(app)?;
        Ok(zoom)
    }

    /// Goes where the map was told to go since the last time. A map made again begins at its corner, at its full size.
    pub(crate) fn follow(&mut self, app: &mut Headless) -> Result<(), String> {
        loop {
            let view = app.screen().id("id:map")?;

            if view != self.view {
                *self = Self {
                    view,
                    applied: 0,
                    scale: 1.0,
                    offset: Point::default(),
                };
            }

            let told: Vec<Command> = app
                .screen()
                .commands()
                .iter()
                .filter(|(id, _)| *id == view)
                .map(|(_, command)| command.clone())
                .collect();

            app.clear_commands();

            let (_, place) = Self::sizes(app)?;
            let mut moved = false;

            for command in told {
                match command {
                    Command::ZoomTo { scale, center, .. } => {
                        let center = center.ok_or("the map is zoomed around no point")?;

                        self.scale = scale;
                        self.offset = point(
                            center.x * scale - place.width / 2.0,
                            center.y * scale - place.height / 2.0,
                        );
                    }
                    Command::ScrollTo { x, y, .. } => {
                        self.applied += 1;
                        self.offset = point(x, y);
                    }
                    _ => continue,
                }

                moved = true;
            }

            if !moved {
                return Ok(());
            }

            self.tell(app)?;
        }
    }

    /// The user zooms the map to `scale` around the middle of its place, with the wheel.
    pub(crate) fn zoomed(&mut self, app: &mut Headless, scale: f32) -> Result<(), String> {
        self.turned(app)?;
        self.pinched(app, scale)
    }

    /// The fingers that are down on the map zoom it to `scale`, around the middle of its place.
    pub(crate) fn pinched(&mut self, app: &mut Headless, scale: f32) -> Result<(), String> {
        let (_, place) = Self::sizes(app)?;
        let (half, by) = (place / 2.0, scale / self.scale);

        self.scale = scale;
        self.offset = point(
            (self.offset.x + half.width) * by - half.width,
            (self.offset.y + half.height) * by - half.height,
        );
        self.tell(app)?;
        self.follow(app)
    }

    /// What a touchpad says of its pinch, where the platform has one.
    pub(crate) fn touchpad(&self, app: &mut Headless, phase: PinchPhase) {
        let mut pinch = PinchEvent::default();

        pinch.phase = phase;
        self.tells(app, EventKind::Pinch, EventPayload::Pinch(pinch));
    }

    /// The user presses an arrow on a station, which the platform tells before it moves the map.
    pub(crate) fn arrow(&self, app: &mut Headless) {
        let mut key = KeyEvent::default();

        key.key = "ArrowRight".into();
        self.tells(app, EventKind::KeyDown, EventPayload::Key(key));
    }

    /// The platform tells `event` to the map.
    fn tells(&self, app: &mut Headless, event: EventKind, payload: EventPayload) {
        app.engine()
            .control()
            .dispatch_event(self.view, event, payload);
        app.settle();
    }

    /// The map goes half of the way to where it was told to go last, and is still on it.
    pub(crate) fn halfway(&mut self, app: &mut Headless) -> Result<(), String> {
        let (_, place) = Self::sizes(app)?;
        let to = (app.screen().commands().iter().rev())
            .find_map(|(id, command)| match command {
                Command::ZoomTo { scale, center, .. } if *id == self.view => {
                    Some((*scale, *center))
                }
                _ => None,
            })
            .ok_or("the map goes nowhere")?;
        let (scale, center) = (to.0, to.1.ok_or("the map is zoomed around no point")?);
        let end = point(
            center.x * scale - place.width / 2.0,
            center.y * scale - place.height / 2.0,
        );

        self.scale = (self.scale + scale) / 2.0;
        self.offset = (self.offset + end) / 2.0;
        self.tell(app)
    }

    /// The user moves the map by `by`, with the wheel.
    pub(crate) fn moved(&mut self, app: &mut Headless, by: Point<Points>) -> Result<(), String> {
        self.turned(app)?;
        self.slid(app, by)
    }

    /// The map moves by `by`, and nothing says why, as when a browser finds a text on it.
    pub(crate) fn slid(&mut self, app: &mut Headless, by: Point<Points>) -> Result<(), String> {
        self.offset += by;
        self.tell(app)?;
        self.follow(app)
    }

    /// The box of `selector`, which is on the map, from the corner of its place, as it is on the screen.
    pub(crate) fn on_screen(
        &self,
        app: &Headless,
        selector: &str,
    ) -> Result<Bounds<Points>, String> {
        let (map, place) = Self::sizes(app)?;
        let corner = bounds_of(app, "id:drawn")?.origin;
        let at = bounds_of(app, selector)?;
        let along = |at: Points, offset: Points, map: Points, place: Points| {
            at * self.scale - offset + ((place - map * self.scale) / 2.0).max(px(0.0))
        };

        Ok(bounds(
            point(
                along(at.left() - corner.x, self.offset.x, map.width, place.width),
                along(at.top() - corner.y, self.offset.y, map.height, place.height),
            ),
            at.size * self.scale,
        ))
    }

    /// The size of the map, then of its place.
    pub(crate) fn sizes(app: &Headless) -> Result<(Size<Points>, Size<Points>), String> {
        Ok((
            bounds_of(app, "id:drawn")?.size,
            bounds_of(app, "id:map")?.size,
        ))
    }

    /// Turns the wheel over the map, by nothing: the map hears who moves it, and the engine does not move it itself.
    pub(crate) fn turned(&self, app: &mut Headless) -> Result<(), String> {
        app.wheel("id:map", Point::default())
    }

    /// Tells the map where it is, within its edges.
    fn tell(&mut self, app: &mut Headless) -> Result<(), String> {
        let (map, place) = Self::sizes(app)?;
        let within = |offset: Points, map: Points, place: Points| {
            offset.min(map * self.scale - place).max(px(0.0))
        };

        self.offset = point(
            within(self.offset.x, map.width, place.width),
            within(self.offset.y, map.height, place.height),
        );

        let control = app.engine().control();

        control.zoom(self.view, self.scale);
        control.scroll(self.view, self.offset, self.applied);
        app.settle();
        Ok(())
    }
}

fn bounds_of(app: &Headless, selector: &str) -> Result<Bounds<Points>, String> {
    let layout = app.screen().layout(selector)?;

    Ok(layout.ok_or_else(|| format!("no {selector}"))?.bounds)
}
