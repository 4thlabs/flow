//! The place of a map: a scroll view of nsh that zooms, in which the map fits, follows its run, and is then where the
//! user puts it, with the fingers, the mouse, the keyboard or its three buttons.

use nsh_base::toolbar;
use nsh_core::element::{ClaimRequest, ResponderEvent, TouchClaim};
use nsh_core::input::PRESS_SLOP;
use nsh_core::prelude::*;
use nsh_core::{
    Cursor, KeyEvent, PinchEvent, PinchPhase, PointerEvents, PointerType, TouchEvent, TouchPhase,
    WheelEvent,
};

use super::sight::{Frame, LEAST, MOST, Sight, is_largest};
use crate::look::{self, Tool};

/// How much one press on a button zooms.
const STEP: f32 = 1.25;

/// What is shown of a map, and by whom.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Held {
    /// What the map shows first, which follows the run.
    First,
    /// The whole map, as the user asked.
    Whole,
    /// What the user chose: nothing else moves it.
    User(Sight),
}

/// What the user did with a map, which outlives its views: what it shows, and the station whose state is open.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Viewed {
    held: Signal<Held>,
    /// The station whose state is shown, if any: one at a time.
    pub(super) open: Signal<Option<String>>,
}

impl Viewed {
    /// A map that the user has not touched.
    pub(crate) fn new() -> Self {
        Self {
            held: signal(Held::First),
            open: signal(None),
        }
    }
}

/// A move of the map that flow asked for, until it ends.
#[derive(Debug, Clone, Copy)]
struct Going {
    to: Sight,
    /// What the map shows once it is there.
    held: Held,
    /// Whether the user made a gesture on the way, which may take the map elsewhere.
    is_cut: bool,
}

/// What a place knows of the moves of its map.
#[derive(Debug, Default)]
struct Moves {
    /// Where flow takes the map. The scroll view says where the map is, and not who moves it: any other move is the
    /// user's, those that no event tells too, such as the search of a browser.
    going: Option<Going>,
    /// Whether a touchpad pinches the map.
    is_pinched: bool,
    /// How many fingers are down.
    fingers: usize,
    /// Whether the last pointer that went down is a mouse.
    is_mouse: bool,
    /// Where the scroll view is, and its zoom: 0 until it says it, and once it may have lost its place.
    offset: Point<Points>,
    scale: f32,
    /// Where it was as the mouse began to pull the map.
    from: Point<Points>,
}

/// The place of a map of `map` points, whose `point` is in the middle when only a part is shown first.
#[derive(Clone, Copy)]
pub(super) struct Place {
    map: Size<Points>,
    point: Memo<Point<Points>>,
    held: Signal<Held>,
    open: Signal<Option<String>>,
    /// The size of the place, while it shows.
    size: Signal<Option<Size<Points>>>,
    /// Whether it shows what it should, and not yet the corner of the map at its full size.
    is_ready: Signal<bool>,
    is_pulled: Signal<bool>,
    scrolled: ElementRef,
    /// Over the station whose state is open, on the place.
    opened: ElementRef,
    moves: Stored<Moves>,
}

impl Place {
    /// The place of a map of `map` points, as `viewed` says. `point` is the one that shows first: it follows it.
    pub(super) fn new(map: Size<Points>, point: Memo<Point<Points>>, viewed: Viewed) -> Self {
        let place = Self {
            map,
            point,
            held: viewed.held,
            open: viewed.open,
            size: signal(None),
            is_ready: signal(false),
            is_pulled: signal(false),
            scrolled: element_ref(),
            opened: element_ref(),
            moves: stored(Moves::default()),
        };

        effect(move || {
            point.get();

            if place.held.get_untracked() == Held::First {
                place.show(true);
            }
        });

        place
    }

    /// The map in its place, which the callers read as it changes.
    fn frame(self) -> Option<Frame> {
        Some(Frame {
            map: self.map,
            place: self.size.get()?,
        })
    }

    /// What the place shows, once it is laid out.
    fn sight(self) -> Option<(Frame, Sight)> {
        let frame = self.frame()?;

        Some((
            frame,
            match self.held.get() {
                Held::First => frame.first(self.point.get()),
                Held::Whole => frame.whole(),
                Held::User(sight) => frame.within(sight),
            },
        ))
    }

    /// The scale at which the map is drawn.
    pub(super) fn scale(self) -> f32 {
        self.sight().map_or(1.0, |(_, sight)| sight.scale)
    }

    /// Takes the scroll view to what it should show.
    fn show(self, animated: bool) {
        let Some((frame, sight)) = untracked(|| self.sight()) else {
            return;
        };
        let held = self.held.get_untracked();

        self.moves.with(|moves| {
            // A platform may say nothing of a map that is already there.
            let is_there = Frame::is_same(frame.at(moves.offset, moves.scale), sight);

            moves.going = (moves.going.is_some() || !is_there).then_some(Going {
                to: sight,
                held,
                is_cut: false,
            });
        });
        self.scrolled.zoom_to(
            sight.scale,
            Some(sight.centre),
            animated && !reduce_motion(),
        );
        self.is_ready.set(true);
    }

    /// Shows `sight`, as the user chose.
    fn choose(self, sight: Sight) {
        self.held.set(Held::User(sight));
        self.show(true);
    }

    /// The place is of `size` now. One that is hidden has none, and may lose what it showed.
    fn laid_out(self, size: Size<Points>) {
        let size = (size.width > px(0.0) && size.height > px(0.0)).then_some(size);

        if self.size.get_untracked() != size {
            self.size.set(size);

            if size.is_none() {
                self.moves.with(|moves| moves.scale = 0.0);
            }

            self.show(false);
        }
    }

    /// The user made a gesture on the map. What it moves while flow takes the map somewhere is theirs, unless the map
    /// still gets there: a gesture that moved nothing leaves it to flow.
    fn cut(self) {
        self.moves.with(|moves| {
            if let Some(going) = &mut moves.going {
                going.is_cut = true;
            }
        });
    }

    /// The scroll view moved: the user keeps the map where they moved it.
    fn scrolled(self, event: &ScrollEvent) {
        let (going, is_held) = self.moves.with(|moves| {
            moves.offset = event.offset;
            moves.scale = event.zoom_scale;
            (moves.going, moves.fingers > 0 || moves.is_pinched)
        });
        let Some((frame, shown)) = untracked(|| self.sight()) else {
            return;
        };

        // As the place changes, the scroll view may say where it is before the map is taken where it should be.
        if event.size != frame.place {
            return;
        }

        let at = frame.at(event.offset, event.zoom_scale);

        if let Some(going) = going {
            if Frame::is_same(at, going.to) {
                self.moves.with(|moves| moves.going = None);

                if self.held.get_untracked() != going.held {
                    self.held.set(going.held);
                }

                return;
            }

            if !going.is_cut {
                return;
            }
        }

        let sight = frame.within(at);

        if !Frame::is_same(sight, shown) {
            self.held.set(Held::User(sight));
        }

        if !is_held {
            self.settle();
        }
    }

    /// Brings back a map that the user made smaller than whole. nsh takes the limits of a zoom once, and the smallest
    /// one follows the size of the place.
    fn settle(self) {
        let (scale, going) = self.moves.with(|moves| (moves.scale, moves.going));

        if going.is_some_and(|going| !going.is_cut) {
            return;
        }

        let is_smaller = untracked(|| self.sight()).is_some_and(|(frame, sight)| {
            frame.is_whole(sight) && !Frame::is_same(Sight { scale, ..sight }, sight)
        });

        if is_smaller {
            self.show(false);
        }
    }

    /// Brings `part` of the map into view, for a station that the keyboard reaches.
    pub(super) fn reveal(self, part: Bounds<Points>) {
        let Some((frame, sight)) = untracked(|| self.sight()) else {
            return;
        };
        let to = frame.showing(sight, part);

        if !Frame::is_same(to, sight) {
            self.choose(to);
        }
    }

    /// Whether the map goes beyond its place.
    fn is_part(self) -> bool {
        self.sight()
            .is_some_and(|(frame, sight)| !frame.is_whole(sight))
    }

    /// The fingers and the mouse on the map, which the scroll view hears too: it is told of them only.
    fn touched(self, event: &TouchEvent) {
        let is_over = matches!(event.phase, TouchPhase::End | TouchPhase::Cancel);
        let down = (event.points.iter())
            .filter(|point| !(is_over && point.changed))
            .count();
        let is_mouse = (event.points.iter()).any(|point| point.pointer_type == PointerType::Mouse);

        self.moves.with(|moves| {
            moves.is_mouse = is_mouse;
            moves.fingers = down;
        });

        // One finger alone may only press: the scroll view says when it drags.
        if down > 1 {
            self.cut();
        }

        if is_over && down == 0 && !is_mouse {
            self.settle();
        }
    }

    /// A touchpad pinches the map, where the platform does not say it as a wheel with Ctrl: the scroll view zooms, and
    /// the map is told of it only.
    fn pinched(self, event: &PinchEvent) {
        let is_over = event.phase == PinchPhase::End;

        self.cut();
        self.moves.with(|moves| moves.is_pinched = !is_over);

        if is_over {
            self.settle();
        }
    }

    /// Whether the mouse pulls the map, and no longer presses what is under it: nsh ends the press beyond that length.
    fn is_pull(self, event: &ResponderEvent) -> bool {
        let moved = event.gesture.delta;

        self.moves.with(|moves| moves.is_mouse)
            && moved.x.0.hypot(moved.y.0) > PRESS_SLOP.0
            && untracked(|| self.is_part())
    }

    /// What the state of the open station goes beside. nsh places what goes beside a view in a scroll view without the
    /// space that it leaves around a content smaller than it: this one is out of the scroll view.
    pub(super) fn opened(self) -> ElementRef {
        self.opened
    }

    /// `content`, the map at its full size, in the place, below its buttons. `opened` is the station whose state is
    /// open, on the map.
    pub(super) fn holding(
        self,
        content: impl IntoElement,
        opened: impl Fn() -> Option<Bounds<Points>> + 'static,
    ) -> View {
        // None while no state is open, and while the place is hidden.
        let station = computed(move || {
            let (part, (frame, sight)) = opened().zip(self.sight())?;

            Some((frame.on_place(sight, part), frame.place))
        });
        let over = computed(move || station.get().map(|(at, _)| at).unwrap_or_default());

        effect(move || {
            let is_out = station
                .get()
                .is_some_and(|(at, place)| !at.intersects(&Bounds::new(Point::default(), place)));

            if is_out {
                self.open.set(None);
            }
        });

        let scrolls = scroll()
            .test_id("map")
            .element_ref(&self.scrolled)
            .flex_1()
            .zoom_range(LEAST, MOST)
            .center_content(true)
            // The map itself says that it goes on, and a bar would be over it.
            .scrollbar(false)
            .opacity(move || if self.is_ready.get() { 1.0_f32 } else { 0.0 })
            .cursor(move || match (self.is_pulled.get(), self.is_part()) {
                (true, _) => Cursor::Grabbing,
                (false, true) => Cursor::Grab,
                (false, false) => Cursor::Auto,
            })
            .on_layout(move |bounds: &Bounds<Points>| self.laid_out(bounds.size))
            .on_scroll(move |event: &ScrollEvent| self.scrolled(event))
            .on_scroll_drag_start(move |_: &Point<Points>| self.cut())
            .on_wheel(move |_: &WheelEvent| self.cut())
            .on_pinch(move |event: &PinchEvent| self.pinched(event))
            .on_key_down(move |_: &KeyEvent| self.cut())
            .on_touch(move |event: &TouchEvent| self.touched(event))
            .claim_touches(TouchClaim::on_move().ask(move |request: &ClaimRequest| {
                if self.is_pull(&request.event) {
                    request.claim();
                }
            }))
            .keep_touches(true)
            .on_responder_grant(move |_: &ResponderEvent| {
                self.cut();
                self.moves.with(|moves| moves.from = moves.offset);
                self.is_pulled.set(true);
            })
            .on_responder_move(move |event: &ResponderEvent| {
                let from = self.moves.with(|moves| moves.from);

                self.scrolled.scroll_to(from - event.gesture.delta, false);
            })
            .on_responder_release(move |_: &ResponderEvent| self.is_pulled.set(false))
            .on_responder_terminate(move |_: &ResponderEvent| self.is_pulled.set(false))
            .child(content);

        view()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .child(scrolls)
            .child(
                view()
                    .element_ref(&self.opened)
                    .absolute()
                    .left(move || over.get().origin.x)
                    .top(move || over.get().origin.y)
                    .w(move || Length::from(over.get().size.width))
                    .h(move || Length::from(over.get().size.height))
                    .pointer_events(PointerEvents::None),
            )
            .child(self.buttons())
    }

    /// The buttons of the map, in the corner where it has the least: each one is off while it would do nothing.
    fn buttons(self) -> impl IntoElement {
        let is_whole = move || !self.is_part();
        let is_largest = move || (self.sight()).is_some_and(|(_, sight)| is_largest(sight.scale));
        let zoom = move |by: f32| {
            if let Some((frame, sight)) = untracked(|| self.sight()) {
                self.choose(frame.zoomed(sight, by));
            }
        };
        look::tools(toolbar().accessibility_label("Zoom of the map")).children([
            look::tool(Tool::Out, "Zoom out")
                .disabled(is_whole)
                .on_press(move |_: &()| {
                    zoom(1.0 / STEP);
                }),
            look::tool(Tool::In, "Zoom in")
                .disabled(is_largest)
                .on_press(move |_: &()| {
                    zoom(STEP);
                }),
            look::tool(Tool::Fit, "Fit the map")
                .disabled(is_whole)
                .on_press(move |_: &()| {
                    self.held.set(Held::Whole);
                    self.show(true);
                }),
        ])
    }
}
