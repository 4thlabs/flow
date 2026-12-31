//! The map of a workflow: its states are stations on lines, laid out by flow-map, and the tasks that a state may ask
//! are stops beside its station, tied to it by a dotted line.

mod drawing;
mod geometry;
mod look;

use flow_api::WorkflowDetail;
use flow_map::{Map, Rect, Text, lay_out};
use nsh_core::element::FONT_SANS;
use nsh_core::prelude::*;

use crate::theme::colour;
use drawing::drawing;
use look::look;

/// The map of `workflow`, at its full size, in a view that scrolls sideways when it is wider: the lines on a canvas
/// that says the map in words, and the stations and the stops above it. When the workflow cannot be laid out, it says
/// why. It is laid out again when the font of the UI changes, as its boxes are measured in it.
pub(crate) fn map(workflow: &WorkflowDetail) -> impl IntoElement + use<> {
    let workflow = workflow.clone();

    dynamic(move || {
        let family = tokens()
            .font(FONT_SANS)
            .map_or_else(|| "sans-serif".to_owned(), ToString::to_string);

        match lay_out(&workflow, |text, kind| look(kind).measure(&family, text)) {
            Ok(map) => drawn(&map).into_element(),
            Err(error) => text(error.to_string())
                .text_color(colour(|theme| theme.quiet))
                .into_element(),
        }
    })
}

/// `map`, drawn: the canvas, then a view for each station and each stop, where the map puts its box.
fn drawn(map: &Map) -> impl IntoElement {
    let size = geometry::size(&map.size);
    let stations = map.stations.iter().map(|station| {
        placed(&station.at, &station.state, Text::Station)
            .rounded_full()
            .bg(colour(|theme| theme.text))
            .text_color(colour(|theme| theme.ground))
    });
    let stops = map.stops.iter().map(|stop| {
        placed(&stop.at, &stop.task, Text::Stop)
            .rounded(px(8.0))
            .bg(colour(|theme| theme.panel))
            .inset_ring(px(1.5))
            .inset_ring_color(colour(|theme| theme.edge))
            .text_color(colour(|theme| theme.quiet))
            // The words of the map say them.
            .accessibility_elements_hidden(true)
    });

    scroll().test_id("map").horizontal().child(
        view()
            .relative()
            .w(size.width)
            .h(size.height)
            .child(
                canvas(drawing(map))
                    .w(size.width)
                    .h(size.height)
                    .role(AccessibilityRole::Image)
                    .label(map.words.clone()),
            )
            .children(stations)
            .children(stops),
    )
}

/// A box of the map at `at`, with `name` in its middle, in the look of `kind`: `at` is already measured with it.
fn placed(at: &Rect, name: &str, kind: Text) -> View {
    let at = geometry::bounds(at);
    let look = look(kind);

    view()
        .absolute()
        .left(at.origin.x)
        .top(at.origin.y)
        .w(at.size.width)
        .h(at.size.height)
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
