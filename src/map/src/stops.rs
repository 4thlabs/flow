//! The stops of a station: the tasks that its task may ask, in a column on its left, each tied to the station.

use crate::{
    geometry::{Point, Rect, Size},
    layout::{RADIUS, spread},
};

/// The space between the column of stops and its station, where the ties run.
const STOP_GAP: f32 = 48.0;

/// The space between two stops of a column.
const STOP_SPACING: f32 = 12.0;

/// The space between the main row and the stops above or below it, which leave it free for the line that comes in.
const ROW_CLEAR: f32 = 8.0;

/// The stops of a station, placed from its left edge and its centre: its left edge is at x 0, its centre at y 0.
#[derive(Debug, Clone, Default)]
pub(crate) struct Stops {
    /// The task of each stop, in the order of the asks.
    pub(crate) tasks: Vec<String>,
    /// The box of each stop, in the same order: the column, from top to bottom.
    rects: Vec<Rect>,
    /// How many stops are above the station, tied into its top face: the first ones.
    above: usize,
    /// Whether the stop after them is on the station's row, tied straight into its left face.
    middle: bool,
}

impl Stops {
    /// The stops of the tasks `asked`, with their sizes, by a station `height` high: stacked on its row for the
    /// `first` station, as no line comes into it from the left; else half of them above the row, rounded up, and the
    /// rest below, so that the row stays free for the line that comes in.
    pub(crate) fn new(asked: Vec<(String, Size)>, height: f32, first: bool) -> Self {
        let count = asked.len();
        let (above, middle) = if first {
            (count / 2, count % 2 == 1)
        } else {
            (count.div_ceil(2), false)
        };
        let right = -STOP_GAP;
        let rect = |size: Size, centre: f32| Rect {
            top_left: Point {
                x: right - size.width,
                y: centre - size.height / 2.0,
            },
            size,
        };
        let mut rects = vec![Rect::default(); count];

        if middle {
            rects[above] = rect(asked[above].1, 0.0);
        }

        // A tie above comes down into the top face through one corner, which needs `RADIUS` before the face.
        let mut edge = if middle {
            rects[above].top() - STOP_SPACING
        } else {
            -ROW_CLEAR
        };

        for i in (0..above).rev() {
            let size = asked[i].1;
            let centre = (edge - size.height / 2.0).min(-height / 2.0 - RADIUS);

            rects[i] = rect(size, centre);
            edge = rects[i].top() - STOP_SPACING;
        }

        let below = above + usize::from(middle);
        let mut edge = if middle {
            rects[above].bottom() + STOP_SPACING
        } else {
            ROW_CLEAR
        };

        for i in below..count {
            let size = asked[i].1;
            let centre = (edge + size.height / 2.0).max(height / 2.0 + RADIUS);

            rects[i] = rect(size, centre);
            edge = rects[i].bottom() + STOP_SPACING;
        }

        Self {
            tasks: asked.into_iter().map(|(task, _)| task).collect(),
            rects,
            above,
            middle,
        }
    }

    /// How many ties come into the top face, the left face and the bottom face.
    pub(crate) fn ties(&self) -> [usize; 3] {
        let middle = usize::from(self.middle);

        [self.above, middle, self.rects.len() - self.above - middle]
    }

    /// How far the column reaches left of the station, with the gap of its ties: 0 with no stop.
    pub(crate) fn extra(&self) -> f32 {
        self.rects
            .iter()
            .map(|rect| -rect.left())
            .fold(0.0, f32::max)
    }

    /// How far the station and its stops reach above and below its centre, for a station `height` high: as negative
    /// and positive numbers.
    pub(crate) fn reach(&self, height: f32) -> (f32, f32) {
        let top = self
            .rects
            .iter()
            .map(Rect::top)
            .fold(-height / 2.0, f32::min);
        let bottom = self
            .rects
            .iter()
            .map(Rect::bottom)
            .fold(height / 2.0, f32::max);

        (top, bottom)
    }

    /// The box of each stop and its tie, by `station`, whose top and bottom faces have `top_ports` and `bottom_ports`:
    /// the ties take the first of them, the nearest stop the leftmost, so that the ties are nested and cross no lane.
    pub(crate) fn place(
        &self,
        station: &Rect,
        top_ports: usize,
        bottom_ports: usize,
    ) -> Vec<(Rect, Vec<Point>)> {
        let centre = station.centre();
        let tops: Vec<f32> = spread(station.left(), station.size.width, top_ports).collect();
        let bottoms: Vec<f32> = spread(station.left(), station.size.width, bottom_ports).collect();
        let below = self.above + usize::from(self.middle);

        self.rects
            .iter()
            .enumerate()
            .map(|(i, rect)| {
                let at = Rect {
                    top_left: Point {
                        x: station.left() + rect.left(),
                        y: centre.y + rect.top(),
                    },
                    size: rect.size,
                };
                let start = Point {
                    x: at.right(),
                    y: at.centre().y,
                };
                let tie = if i < self.above {
                    let x = tops[self.above - 1 - i];

                    vec![
                        start,
                        Point { x, y: start.y },
                        Point {
                            x,
                            y: station.top(),
                        },
                    ]
                } else if i < below {
                    vec![
                        start,
                        Point {
                            x: station.left(),
                            y: start.y,
                        },
                    ]
                } else {
                    let x = bottoms[i - below];

                    vec![
                        start,
                        Point { x, y: start.y },
                        Point {
                            x,
                            y: station.bottom(),
                        },
                    ]
                };

                (at, tie)
            })
            .collect()
    }
}
