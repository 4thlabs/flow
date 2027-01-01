//! The map of a workflow: its states are stations on lines, laid out by flow-map, and the tasks that a state may ask
//! are stops beside its station, tied to it by a dotted line. With a run, a train shows where it is.

mod drawing;
mod geometry;
mod look;
mod panel;

use std::cell::Cell;
use std::rc::Rc;

use flow_api::{Run, Status, WorkflowDetail};
use flow_map::{Map, Rect, Text, lay_out};
use nsh_base::{PopoverEvent, button, popover};
use nsh_core::element::FONT_SANS;
use nsh_core::prelude::*;
use nsh_core::{LayoutCurve, LayoutTransition, TransformKind};

use crate::runs::{lit, tone};
use crate::theme::colour;
use drawing::{drawing, wire};
use look::look;
use panel::panel;

/// How far the train reaches beyond the station of the run, on its left and its right, then above and below it.
const HALO: (f32, f32) = (8.0, 8.0);

/// How long the train takes from one station to the next, in milliseconds.
const SLIDE_MS: f32 = 800.0;

/// How far beyond the train each side of its ring grows, while the run works.
const RING: f32 = 18.0;

/// How long the ring takes to grow and fade, in milliseconds.
const RING_MS: f32 = 1800.0;

/// The map of `workflow`, at its full size, in the middle of a view that scrolls sideways when it is wider: the lines
/// on a canvas that says the map in words, and the stations and the stops above it. When the workflow cannot be laid
/// out, it says why. It is laid out again when the font of the UI changes, as its boxes are measured in it.
///
/// `run` gives the run on the map, read again as it changes: a train around the station of its state, in the tone of
/// what it does, and the stop of the task that it asked lit, its tie flowing. `|| None` draws the map alone.
pub(crate) fn map<R>(workflow: &WorkflowDetail, run: R) -> impl IntoElement + use<R>
where
    R: Fn() -> Option<Run> + Copy + 'static,
{
    let workflow = Rc::new(workflow.clone());
    let run = computed(run);

    dynamic(move || {
        let family = tokens()
            .font(FONT_SANS)
            .map_or_else(|| "sans-serif".to_owned(), ToString::to_string);

        match lay_out(&workflow, |text, kind| look(kind).measure(&family, text)) {
            Ok(map) => drawn(&map, &workflow, run).into_element(),
            Err(error) => text(error.to_string())
                .text_color(colour(|theme| theme.quiet))
                .into_element(),
        }
    })
}

/// `map` of `workflow`, drawn with `run` on it: the canvas, the wire of the lit stop and the train, then a button for
/// each station, whose press shows its state, and a view for each stop, where the map puts its box.
fn drawn(map: &Map, workflow: &Rc<WorkflowDetail>, run: Memo<Option<Run>>) -> impl IntoElement {
    let size = geometry::size(&map.size);
    let radius = px(map.radius);
    let words = map.words.clone();
    let ties: Vec<_> = map.stops.iter().map(|stop| stop.tie.clone()).collect();
    let tasks: Vec<_> = map.stops.iter().map(|stop| stop.task.clone()).collect();
    let keys: Vec<_> = map
        .stops
        .iter()
        .map(|stop| (stop.state.clone(), stop.task.clone()))
        .collect();
    let lit_stop = computed(move || {
        run.with(|run| {
            let run = run.as_ref()?;
            let task = lit(run)?;

            keys.iter()
                .position(|(state, asked)| *state == run.state && asked == task)
        })
    });
    let offset = animated_value(0.0);
    let flowing =
        Animation::timing(&offset, -28.0, Timing::new(1000.0, Easing::Linear)).looped(None);
    // nsh's timings do not read reduced motion themselves.
    let flows = computed(move || !reduce_motion() && lit_stop.with(Option::is_some));

    effect(move || {
        if flows.get() {
            let _ = flowing.start();
        } else {
            flowing.stop();
        }
    });

    let (text_ink, ground) = (colour(|theme| theme.text), colour(|theme| theme.ground));
    let (working, plain, edge) = (
        colour(|theme| theme.working),
        colour(|theme| theme.panel),
        colour(|theme| theme.edge),
    );
    let quiet = colour(|theme| theme.quiet);
    // The station whose state is shown, if any: one at a time.
    let shown = signal(None::<String>);
    let stations = map.stations.iter().map(|station| {
        let name = station.state.clone();
        let tone = {
            let name = name.clone();

            move || {
                run.with(|run| match run {
                    Some(run) if run.state == name => colour(tone(&run.status)),
                    _ => text_ink,
                })
            }
        };
        let state = workflow.states.iter().find(|state| state.name == name);
        let at = geometry::bounds(&station.at);
        let is_shown = {
            let name = name.clone();

            move || shown.with(|shown| shown.as_ref() == Some(&name))
        };

        view().absolute().left(at.origin.x).top(at.origin.y).child(
            popover()
                .open(move || Some(is_shown()))
                .margin(px(8.0))
                .offset(px(6.0))
                .on_open_change(move |event: &PopoverEvent| {
                    let PopoverEvent::OpenChange(open, _) = event else {
                        return;
                    };

                    shown.update(|shown| {
                        if *open {
                            *shown = Some(name.clone());
                        } else if shown.as_ref() == Some(&name) {
                            *shown = None;
                        }
                    });
                })
                .trigger(
                    named(button(), &station.at, &station.state, Text::Station)
                        .accessibility_label(station.state.clone())
                        .rounded_full()
                        .bg(tone)
                        .text_color(ground),
                )
                .children(state.map(|state| panel(workflow, state))),
        )
    });
    let stops = map.stops.iter().enumerate().map(|(i, stop)| {
        let on = move || lit_stop.get() == Some(i);

        let at = geometry::bounds(&stop.at);

        named(view(), &stop.at, &stop.task, Text::Stop)
            .absolute()
            .left(at.origin.x)
            .top(at.origin.y)
            .rounded(px(8.0))
            .bg(move || if on() { working } else { plain })
            .inset_ring(px(1.5))
            .inset_ring_color(move || if on() { working } else { edge })
            .text_color(move || if on() { ground } else { quiet })
            // The words of the map say them.
            .accessibility_elements_hidden(true)
    });
    let label = move || {
        let said = run.with(|run| {
            let Some(run) = run else {
                return words.clone();
            };
            let with = lit_stop
                .get()
                .map(|i| format!(", with {}", tasks[i]))
                .unwrap_or_default();

            format!(
                "{words} {} is at {}, {}{with}.",
                run.name, run.state, run.status
            )
        });

        SharedString::from(said)
    };
    let wired = dynamic(move || {
        lit_stop.get().map(|i| {
            canvas(wire(&ties[i], radius, &offset))
                .test_id("wire")
                .absolute()
                .w(size.width)
                .h(size.height)
                .accessibility_elements_hidden(true)
        })
    });

    // In the middle when it is narrower than its place, and from its left edge when it is wider.
    view().items_center().child(
        scroll()
            .test_id("map")
            .horizontal()
            .max_w(relative(1.0))
            .child(
                view()
                    .test_id("drawn")
                    .relative()
                    .w(size.width)
                    .h(size.height)
                    .child(
                        canvas(drawing(map))
                            .w(size.width)
                            .h(size.height)
                            .role(AccessibilityRole::Image)
                            .label(label),
                    )
                    .child(wired)
                    .child(train(map, run))
                    .children(stations)
                    .children(stops),
            ),
    )
}

/// The train of `run`: a halo around the station of its state, in the tone of what it does, that slides to the next
/// station when the state changes, and rings while the run works. It is there at once when the user asks for less
/// motion, and not there while the state is no station of the map.
fn train(map: &Map, run: Memo<Option<Run>>) -> impl IntoElement {
    let stations: Vec<_> = map
        .stations
        .iter()
        .map(|station| (station.state.clone(), halo(&station.at)))
        .collect();
    let frame = computed(move || {
        run.with(|run| {
            let run = run.as_ref()?;

            stations
                .iter()
                .find(|(state, _)| *state == run.state)
                .map(|&(_, frame)| frame)
        })
    });
    let shown = computed(move || frame.with(Option::is_some));
    let rings = computed(move || {
        !reduce_motion()
            && run.with(|run| {
                run.as_ref()
                    .is_some_and(|run| run.status == Status::Working)
            })
    });
    // How far the ring has grown, from 0 to 1, over and over.
    let grown = animated_value(0.0);
    let ringing =
        Animation::timing(&grown, 1.0, Timing::new(RING_MS, Easing::EaseOut)).looped(None);

    effect(move || {
        if rings.get() {
            let _ = ringing.start();
        } else {
            ringing.stop();
        }
    });

    dynamic(move || {
        if !shown.get() {
            return None;
        }

        let slides = element_ref();
        let first = Cell::new(true);
        let ground = move || {
            run.with(|run| {
                run.as_ref().map_or(AdaptiveColor::default(), |run| {
                    colour(tone(&run.status)).opacity(0.32)
                })
            })
        };

        effect(move || {
            frame.with(|_| ());

            // Where it starts, it is at once.
            if !first.replace(false) {
                slides.animate_layout(LayoutTransition::new(
                    LayoutCurve::bezier(0.5, 0.0, 0.15, 1.0),
                    SLIDE_MS,
                ));
            }
        });

        Some(
            view()
                .test_id("train")
                .element_ref(&slides)
                .absolute()
                .style_with(move |style| {
                    let at = frame.get().unwrap_or_default();

                    style
                        .left(at.origin.x)
                        .top(at.origin.y)
                        .w(at.size.width)
                        .h(at.size.height)
                })
                .rounded_full()
                .bg(ground)
                .accessibility_elements_hidden(true)
                .child(dynamic(move || {
                    let at = frame.get().filter(|_| rings.get())?;

                    Some(ring(at.size, &grown))
                })),
        )
    })
}

/// The ring of a train of `size`, as `grown` goes from 0 to 1: each of its sides `RING` further out, as it fades.
fn ring(size: Size<Points>, grown: &AnimatedValue) -> View {
    let wider = |side: Points| 1.0 + 2.0 * RING / side.0;

    view()
        .test_id("ring")
        .size_full()
        .rounded_full()
        .bg(colour(|theme| theme.working).opacity(0.5))
        .bind_opacity(&grown.interpolate(&[0.0, 1.0], &[1.0, 0.0]))
        .bind_transform(
            TransformKind::ScaleX,
            &grown.interpolate(&[0.0, 1.0], &[1.0, wider(size.width)]),
        )
        .bind_transform(
            TransformKind::ScaleY,
            &grown.interpolate(&[0.0, 1.0], &[1.0, wider(size.height)]),
        )
}

/// The frame of the train around a station at `at`.
fn halo(at: &Rect) -> Bounds<Points> {
    let at = geometry::bounds(at);
    let (x, y) = (px(HALO.0), px(HALO.1));

    bounds(
        point(at.origin.x - x, at.origin.y - y),
        size(at.size.width + x * 2.0, at.size.height + y * 2.0),
    )
}

/// `element` as a box of the map at `at`, of its size, with `name` in its middle, in the look of `kind`: `at` is
/// already measured with it.
fn named<E: Styled + ParentElement>(element: E, at: &Rect, name: &str, kind: Text) -> E {
    let look = look(kind);

    element
        .w(px(at.size.width))
        .h(px(at.size.height))
        .items_center()
        .justify_center()
        .child(
            text(name.to_owned())
                .text_size(px(look.size))
                .font_weight(look.weight)
                .allow_font_scaling(false),
        )
}

#[cfg(test)]
mod tests;
