//! What a place shows of a map: at which scale, and around which of its points. Sizes alone: no view.

use nsh_core::prelude::*;

/// The smallest scale of a map whose texts are still read: its smallest one, of 14 points, is then of 9.
const READ: f32 = 0.65;

/// The smallest scale of all, of a map in a place much too small for it.
pub(super) const LEAST: f32 = 0.05;

/// The largest scale that the user gives a map.
pub(super) const MOST: f32 = 2.0;

/// How much of a scale is no change of it: a platform gives back those that it was given, rounded.
const SAME_SCALE: f32 = 0.002;

/// How much of a distance on the screen is no move, in points.
const SAME_PLACE: f32 = 1.0;

/// What a place shows of a map: `scale`, and `centre`, the point of the map at its full size in the middle of the
/// place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Sight {
    pub(super) scale: f32,
    pub(super) centre: Point<Points>,
}

/// A map at its full size, and the place that shows it. The map holds its own margin around its stations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Frame {
    pub(super) map: Size<Points>,
    pub(super) place: Size<Points>,
}

impl Frame {
    /// The scale of the whole map: as large as the place takes, and its full size at most.
    fn whole_scale(&self) -> f32 {
        (self.place.width / self.map.width)
            .min(self.place.height / self.map.height)
            .clamp(LEAST, 1.0)
    }

    /// The whole map.
    pub(super) fn whole(&self) -> Sight {
        self.within(Sight {
            scale: self.whole_scale(),
            centre: middle(self.map),
        })
    }

    /// What shows before the user asks for anything: the whole map, or, when its texts could not be read, the part
    /// around `point` at the smallest scale that lets them.
    pub(super) fn first(&self, point: Point<Points>) -> Sight {
        if self.whole_scale() >= READ {
            return self.whole();
        }

        self.within(Sight {
            scale: READ,
            centre: point,
        })
    }

    /// The nearest to `sight` that the map can take: no smaller than whole, no larger than [`MOST`], and with no empty
    /// space at an edge of the place while the map goes beyond the other one. What is smaller than the place is in its
    /// middle.
    pub(super) fn within(&self, sight: Sight) -> Sight {
        let scale = sight.scale.clamp(self.whole_scale(), MOST);
        let along = |centre: Points, map: Points, place: Points| {
            let half = place / (2.0 * scale);

            if half * 2.0 >= map {
                map / 2.0
            } else {
                centre.max(half).min(map - half)
            }
        };

        Sight {
            scale,
            centre: point(
                along(sight.centre.x, self.map.width, self.place.width),
                along(sight.centre.y, self.map.height, self.place.height),
            ),
        }
    }

    /// `sight`, `by` times as large, around the same point.
    pub(super) fn zoomed(&self, sight: Sight, by: f32) -> Sight {
        self.within(Sight {
            scale: sight.scale * by,
            ..sight
        })
    }

    /// What a scroll view shows at `offset`, its content at `scale`, in its middle when it is smaller than it.
    pub(super) fn at(&self, offset: Point<Points>, scale: f32) -> Sight {
        let along = |offset: Points, map: Points, place: Points| {
            if map * scale <= place {
                map / 2.0
            } else {
                (offset + place / 2.0) / scale
            }
        };

        Sight {
            scale,
            centre: point(
                along(offset.x, self.map.width, self.place.width),
                along(offset.y, self.map.height, self.place.height),
            ),
        }
    }

    /// `sight`, moved by the least that shows `part` of the map, or its start when it is larger than the place.
    pub(super) fn showing(&self, sight: Sight, part: Bounds<Points>) -> Sight {
        let along = |centre: Points, start: Points, end: Points, place: Points| {
            let half = place / (2.0 * sight.scale);

            centre.max(end - half).min(start + half)
        };

        self.within(Sight {
            centre: point(
                along(sight.centre.x, part.left(), part.right(), self.place.width),
                along(sight.centre.y, part.top(), part.bottom(), self.place.height),
            ),
            ..sight
        })
    }

    /// Where `part` of the map is in the place, from its corner, as `sight` shows it.
    pub(super) fn on_place(&self, sight: Sight, part: Bounds<Points>) -> Bounds<Points> {
        let corner = (part.origin - sight.centre) * sight.scale;

        Bounds::new(
            corner + middle(self.place),
            size(
                part.size.width * sight.scale,
                part.size.height * sight.scale,
            ),
        )
    }

    /// Whether `sight` shows the whole map, which is then as small as it goes.
    pub(super) fn is_whole(&self, sight: Sight) -> bool {
        sight.scale <= self.whole_scale() + SAME_SCALE
    }

    /// Whether `one` and `other` show the same.
    pub(super) fn is_same(one: Sight, other: Sight) -> bool {
        let moved = one.centre - other.centre;

        (one.scale - other.scale).abs() <= SAME_SCALE
            && (moved.x.abs().max(moved.y.abs()) * one.scale).0 <= SAME_PLACE
    }
}

/// Whether `scale` is as large as a map goes.
pub(super) fn is_largest(scale: f32) -> bool {
    scale >= MOST - SAME_SCALE
}

/// The middle of `size`.
fn middle(size: Size<Points>) -> Point<Points> {
    point(size.width / 2.0, size.height / 2.0)
}

/// How far around each of `boxes`, drawn at `scale`, a press still reaches it, in points of the map, so that it has
/// `finger` points on the screen on each of its sides: as far as the middle of what parts it from another one at most.
pub(super) fn reaches(boxes: &[Bounds<Points>], scale: f32, finger: f32) -> Vec<EdgeInsets> {
    let lacks = |side: Points| ((px(finger / scale) - side) / 2.0).max(px(0.0));

    boxes
        .iter()
        .enumerate()
        .map(|(i, at)| {
            let (mut x, mut y) = (lacks(at.size.width), lacks(at.size.height));

            for (_, other) in boxes.iter().enumerate().filter(|(j, _)| *j != i) {
                let apart_x = (other.left() - at.right()).max(at.left() - other.right());
                let apart_y = (other.top() - at.bottom()).max(at.top() - other.bottom());

                // Parted on the two sides, they are on the one where they are the farthest.
                if apart_x >= apart_y {
                    x = x.min((apart_x / 2.0).max(px(0.0)));
                } else {
                    y = y.min((apart_y / 2.0).max(px(0.0)));
                }
            }

            EdgeInsets {
                top: y,
                right: x,
                bottom: y,
                left: x,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map of `map` in a place of `place`.
    fn frame(map: (f32, f32), place: (f32, f32)) -> Frame {
        Frame {
            map: size(px(map.0), px(map.1)),
            place: size(px(place.0), px(place.1)),
        }
    }

    fn sight(scale: f32, x: f32, y: f32) -> Sight {
        Sight {
            scale,
            centre: point(px(x), px(y)),
        }
    }

    /// The point where a test has its run.
    fn run() -> Point<Points> {
        point(px(900.0), px(50.0))
    }

    #[test]
    fn a_map_that_fits_is_whole_at_its_full_size_at_most() {
        assert_eq!(
            frame((400.0, 200.0), (900.0, 600.0)).first(run()),
            sight(1.0, 200.0, 100.0)
        );
    }

    #[test]
    fn a_part_is_on_the_place_where_the_map_is_drawn() {
        let part = Bounds::new(point(px(100.0), px(50.0)), size(px(80.0), px(30.0)));
        let at = |map, place, shown: fn(&Frame) -> Sight| {
            let frame = frame(map, place);

            frame.on_place(shown(&frame), part)
        };

        // Smaller than its place, the map is in the middle.
        assert_eq!(
            at((400.0, 200.0), (900.0, 600.0), Frame::whole),
            Bounds::new(point(px(350.0), px(250.0)), part.size)
        );
        // Larger, from its corner.
        assert_eq!(
            at((400.0, 200.0), (400.0, 200.0), |_| sight(2.0, 100.0, 50.0)),
            Bounds::new(point(px(200.0), px(100.0)), size(px(160.0), px(60.0)))
        );
    }

    #[test]
    fn a_map_is_made_smaller_to_fit_a_narrow_place_and_a_low_one() {
        assert_eq!(
            frame((1000.0, 200.0), (800.0, 600.0)).first(run()),
            sight(0.8, 500.0, 100.0)
        );
        assert_eq!(
            frame((1000.0, 200.0), (1400.0, 150.0)).first(run()),
            sight(0.75, 500.0, 100.0)
        );
    }

    #[test]
    fn a_map_too_small_to_read_shows_the_run_with_no_empty_space_at_an_edge() {
        let frame = frame((1000.0, 100.0), (325.0, 130.0));

        // 500 points of the map show: the run is in the middle where it can, else the map is at its edge.
        for (at, middle) in [(400.0, 400.0), (900.0, 750.0), (10.0, 250.0)] {
            assert!(Frame::is_same(
                frame.first(point(px(at), px(50.0))),
                sight(0.65, middle, 50.0)
            ));
        }
    }

    #[test]
    fn the_whole_map_shows_even_when_it_is_too_small_to_read() {
        let frame = frame((1000.0, 100.0), (325.0, 130.0));

        assert_eq!(frame.whole(), sight(0.325, 500.0, 50.0));
        assert!(frame.is_whole(frame.whole()));
        assert!(!frame.is_whole(frame.first(run())));
    }

    #[test]
    fn a_zoom_goes_from_the_whole_map_to_twice_its_size_around_the_same_point() {
        let frame = frame((1000.0, 1000.0), (500.0, 500.0));
        let middle = sight(1.0, 400.0, 600.0);

        assert_eq!(frame.zoomed(middle, 1.25), sight(1.25, 400.0, 600.0));
        assert_eq!(frame.zoomed(middle, 3.0).scale, MOST);
        assert!(is_largest(frame.zoomed(middle, 3.0).scale));
        assert!(!is_largest(1.9));
        assert_eq!(frame.zoomed(middle, 0.1), frame.whole());
    }

    #[test]
    fn a_map_never_leaves_its_place() {
        let frame = frame((1000.0, 100.0), (500.0, 200.0));

        assert_eq!(
            frame.within(sight(1.0, -300.0, 900.0)),
            sight(1.0, 250.0, 50.0)
        );
        assert_eq!(
            frame.within(sight(1.0, 5000.0, 50.0)),
            sight(1.0, 750.0, 50.0)
        );
    }

    #[test]
    fn what_a_scroll_view_shows_is_read_from_its_offset() {
        let frame = frame((1000.0, 100.0), (500.0, 200.0));
        let offset = point(px(300.0), px(0.0));

        assert_eq!(frame.at(offset, 1.0), sight(1.0, 550.0, 50.0));
        assert_eq!(frame.at(offset, 2.0), sight(2.0, 275.0, 50.0));
    }

    #[test]
    fn a_part_out_of_view_comes_in_by_the_least() {
        let frame = frame((1000.0, 100.0), (500.0, 200.0));
        let part = |x: f32, width: f32| bounds(point(px(x), px(30.0)), size(px(width), px(32.0)));
        let start = sight(1.0, 250.0, 50.0);

        assert_eq!(frame.showing(start, part(100.0, 80.0)), start);
        assert_eq!(
            frame.showing(start, part(600.0, 80.0)),
            sight(1.0, 430.0, 50.0)
        );
        assert_eq!(
            frame.showing(sight(1.0, 750.0, 50.0), part(100.0, 80.0)),
            sight(1.0, 350.0, 50.0)
        );
    }

    #[test]
    fn a_finger_reaches_a_small_station_and_never_the_one_beside_it() {
        let at = |x: f32, y: f32| bounds(point(px(x), px(y)), size(px(60.0), px(30.0)));

        // At half its size, 88 points of the map are 44 on the screen.
        assert_eq!(
            reaches(&[at(0.0, 0.0)], 0.5, 44.0),
            [EdgeInsets {
                top: px(29.0),
                right: px(14.0),
                bottom: px(29.0),
                left: px(14.0),
            }]
        );
        assert_eq!(
            reaches(&[at(0.0, 0.0)], 2.0, 44.0),
            [EdgeInsets::all(px(0.0))]
        );

        // One 10 points at its right, and one 20 points below.
        let near = reaches(&[at(0.0, 0.0), at(70.0, 0.0), at(0.0, 50.0)], 0.5, 44.0);

        assert_eq!((near[0].right, near[1].left), (px(5.0), px(5.0)));
        assert_eq!((near[0].bottom, near[2].top), (px(10.0), px(10.0)));
    }
}
