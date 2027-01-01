//! The points, sizes and boxes of flow-map as nsh's: the one place that converts them.

use nsh_core::prelude::*;

/// `point` of the map, in points.
pub(super) fn point(point: &flow_map::Point) -> Point<Points> {
    nsh_core::prelude::point(px(point.x), px(point.y))
}

/// `size` of the map, in points.
pub(super) fn size(size: &flow_map::Size) -> Size<Points> {
    nsh_core::prelude::size(px(size.width), px(size.height))
}

/// `rect` of the map, in points.
pub(super) fn bounds(rect: &flow_map::Rect) -> Bounds<Points> {
    Bounds {
        origin: point(&rect.top_left),
        size: size(&rect.size),
    }
}
