//! The lines and the ties of a map, drawn on a canvas below its stations and its stops, and the wire of the stop at
//! work.

use flow_map::{Map, Side};
use nsh_core::canvas::LineCap;
use nsh_core::prelude::*;

use super::geometry;
use crate::theme::colour;

/// The lines of `map`, then the ties of its stops, dotted. The lines on the main line and above it are in `track`;
/// those below it, the ways back, in `track` drawn toward `attention`, and thinner.
pub(super) fn drawing(map: &Map) -> Painter {
    let track = colour(|theme| theme.track).dark;
    let back = track.mix_oklab(colour(|theme| theme.attention).dark, 0.72);
    let radius = px(map.radius);
    let lines = |side: fn(Side) -> bool| {
        map.lines
            .iter()
            .filter(move |line| side(line.side))
            .map(|line| line.points.as_slice())
    };

    let painter = Painter::new()
        .line_cap(LineCap::Round)
        .stroke_color(track)
        .line_width(px(10.0));
    let painter = lines(|side| side != Side::Below)
        .fold(painter, |painter, points| path(painter, points, radius));
    let painter = painter.stroke_color(back).line_width(px(7.0));
    let painter = lines(|side| side == Side::Below)
        .fold(painter, |painter, points| path(painter, points, radius));
    let painter = painter
        .stroke_color(colour(|theme| theme.edge).dark)
        .line_width(px(3.0))
        .line_dash(&[px(2.0), px(9.0)]);

    map.stops
        .iter()
        .fold(painter, |painter, stop| path(painter, &stop.tie, radius))
}

/// The tie of the stop at work, in `working` and dashed, its dashes flowing as `offset` moves: over the ties of
/// [`drawing`].
pub(super) fn wire(tie: &[flow_map::Point], radius: Points, offset: &AnimatedValue) -> Painter {
    let painter = Painter::new()
        .line_cap(LineCap::Round)
        .stroke_color(colour(|theme| theme.working).dark)
        .line_width(px(4.0))
        .line_dash(&[px(14.0), px(14.0)])
        .line_dash_offset(offset);

    path(painter, tie, radius)
}

/// Strokes the path through `points`, from the first to the last, each corner between rounded with `radius`: the map
/// makes each piece long enough for it.
fn path(painter: Painter, points: &[flow_map::Point], radius: Points) -> Painter {
    let points: Vec<Point<Points>> = points.iter().map(geometry::point).collect();
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return painter;
    };
    let painter = painter.begin_path().move_to(first.x, first.y);

    points[1..]
        .windows(2)
        .fold(painter, |painter, pair| {
            painter.arc_to(pair[0], pair[1], radius)
        })
        .line_to(last.x, last.y)
        .stroke()
}
