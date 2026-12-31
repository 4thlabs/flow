//! The places of the stations and the paths of the lines of a map.
//!
//! The states of the main line are columns, from left to right, on one row. A line between two neighbours of the
//! main line is a straight piece of it. Each other line leaves a face of its station by a port, runs in a lane on its
//! side of the main line, and comes into a port of the other: a skip runs above the main line, a way back below it,
//! and a line to or from a state off it on the side of that state. On each side, a skyline gives the lanes: the lines
//! of the main line first, then those of the states off it, each from the shortest to the longest, so that nested
//! lines never cross. Then each state off the line goes beyond every lane over its own width, its lines coming into
//! its face toward the main line.

use std::collections::BTreeMap;

use flow_api::WorkflowDetail;

use crate::{
    error::{MapError, Problem},
    geometry::{Point, Rect, Size},
    main_line::main_line,
    off_line::{Place, neighbours, places, settle},
    words::words,
};

/// How round the corners of the lines are, which the UI draws.
const RADIUS: f32 = 16.0;

/// The least space between two ports of a face: a line that leaves and comes back to its station turns twice there.
pub(crate) const PORT_GAP: f32 = 2.0 * RADIUS;

/// The space between a row of stations and its first lane, and between two lanes.
const LANE: f32 = 36.0;

/// The space between two stations of a row.
pub(crate) const COLUMN_GAP: f32 = 64.0;

/// The space around the map.
pub(crate) const MARGIN: f32 = 24.0;

/// What a text of the map is, which the UI measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Text {
    /// The name of a state, in its station.
    Station,
}

/// A workflow laid out as a metro map.
#[derive(Debug, Clone, PartialEq)]
pub struct Map {
    /// Its size, which holds every station and every line.
    pub size: Size,
    /// How round the corners of the lines are.
    pub radius: f32,
    /// A station for each state, in the order of the detail.
    pub stations: Vec<Station>,
    /// A line for each pair of states that a way out joins, in the order of the detail.
    pub lines: Vec<Line>,
    /// The map in words, for a screen reader.
    pub words: String,
}

/// A state, where the map puts it.
#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    /// The name of the state.
    pub state: String,
    /// Its box, as wide as its text measures, or wider when its lines need the room.
    pub at: Rect,
}

/// The ways out from one state to another, drawn as one line.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The state they leave.
    pub from: String,
    /// The state they go to.
    pub to: String,
    /// Their ids, in the order they are tried.
    pub ids: Vec<String>,
    /// Where the line runs.
    pub side: Side,
    /// Its path: its two ends, on the faces of its stations, and its corners between, each a right angle that the UI
    /// rounds with the radius of the map.
    pub points: Vec<Point>,
}

/// Where a line runs, from the main line, or where a station off it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// On the main line, between two neighbours.
    Main,
    /// Above it: a way forward that skips states, or a line to or from a state above it.
    Above,
    /// Below it: a way back, or a line to or from a state below it.
    Below,
}

/// A face of a station, where a line leaves or comes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Face {
    Left,
    Right,
    Top,
    Bottom,
}

/// The ways out between two states, by their indices in the detail.
#[derive(Debug)]
pub(crate) struct Pair {
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) ids: Vec<String>,
}

/// Lays out `workflow` as a metro map. `measure` gives the size of the box of a text as the UI draws it, with its
/// padding and its border: the layout places and spaces the boxes, and knows no font.
///
/// The same workflow and the same measures always give the same map.
///
/// # Errors
///
/// When two states have the same name, or when the first state or a way out names no state, with each of them.
pub fn lay_out(
    workflow: &WorkflowDetail,
    measure: impl Fn(&str, Text) -> Size,
) -> Result<Map, MapError> {
    let (first, pairs) = pairs(workflow)?;
    let count = workflow.states.len();
    let mut next = vec![Vec::new(); count];

    for pair in &pairs {
        next[pair.from].push(pair.to);
    }

    let main = main_line(&next, first);
    let (place, order) = places(&pairs, &main, count);
    let sides: Vec<Side> = pairs.iter().map(|pair| side(&place, pair)).collect();
    let faces: Vec<[Face; 2]> = pairs
        .iter()
        .zip(&sides)
        .map(|(pair, &side)| faces(&place, pair, side))
        .collect();
    let ports_on = |state: usize, face: Face| ends_at(&pairs, &faces, state, face).len();
    let sizes = sizes(workflow, &measure, &ports_on);
    let lefts = lefts(&pairs, &faces, &place, &main, &order, &sizes);
    let extents: Vec<(f32, f32)> = pairs
        .iter()
        .map(|pair| {
            let ends = [pair.from, pair.to];
            let left = ends.map(|state| lefts[state]);
            let right = ends.map(|state| lefts[state] + sizes[state].width);

            (left[0].min(left[1]), right[0].max(right[1]))
        })
        .collect();
    let levels = levels(&place, &pairs, &sides, &extents);

    // How far each station off the main line is from it: past every lane of its side over its width.
    let depths: Vec<f32> = (0..count)
        .map(|state| {
            let (left, right) = (lefts[state], lefts[state] + sizes[state].width);
            let side = place[state].side();
            let under = (0..pairs.len())
                .filter(|&line| {
                    sides[line] == side && extents[line].0 <= right && left <= extents[line].1
                })
                .map(|line| levels[line])
                .max()
                .unwrap_or(0);

            lanes(under + 1)
        })
        .collect();
    let reach = |side: Side| {
        let lanes = (0..pairs.len())
            .filter(|&line| sides[line] == side)
            .map(|line| lanes(levels[line]));
        let stations = (0..count)
            .filter(|&state| {
                !matches!(place[state], Place::Column(_)) && place[state].side() == side
            })
            .map(|state| depths[state] + sizes[state].height);

        lanes.chain(stations).fold(0.0, f32::max)
    };
    let tallest = main
        .iter()
        .map(|&state| sizes[state].height)
        .fold(0.0, f32::max);

    let main_top = MARGIN + reach(Side::Above);
    let main_bottom = main_top + tallest;
    let main_middle = (main_top + main_bottom) / 2.0;

    let rects: Vec<Rect> = (0..count)
        .map(|state| {
            let height = sizes[state].height;
            let top = match place[state].side() {
                Side::Main => main_middle - height / 2.0,
                Side::Above => main_top - depths[state] - height,
                Side::Below => main_bottom + depths[state],
            };

            Rect {
                top_left: Point {
                    x: lefts[state],
                    y: top,
                },
                size: sizes[state],
            }
        })
        .collect();
    let lane_ys: Vec<f32> = sides
        .iter()
        .zip(&levels)
        .map(|(side, &level)| match side {
            Side::Main => main_middle,
            Side::Above => main_top - lanes(level),
            Side::Below => main_bottom + lanes(level),
        })
        .collect();
    let ports = ports(&pairs, &faces, &rects, &lane_ys);

    let lines: Vec<Line> = pairs
        .iter()
        .enumerate()
        .map(|(line, pair)| Line {
            from: workflow.states[pair.from].name.clone(),
            to: workflow.states[pair.to].name.clone(),
            ids: pair.ids.clone(),
            side: sides[line],
            points: points(
                sides[line],
                [&rects[pair.from], &rects[pair.to]],
                faces[line],
                ports[line],
                lane_ys[line],
            ),
        })
        .collect();
    let centres: Vec<f32> = rects.iter().map(|rect| rect.centre().x).collect();
    let words = words(workflow, &place, &centres, &pairs, &sides);

    Ok(Map {
        size: Size {
            width: rects.iter().map(Rect::right).fold(0.0, f32::max) + MARGIN,
            height: main_bottom + reach(Side::Below) + MARGIN,
        },
        radius: RADIUS,
        stations: workflow
            .states
            .iter()
            .zip(rects)
            .map(|(state, at)| Station {
                state: state.name.clone(),
                at,
            })
            .collect(),
        lines,
        words,
    })
}

/// The first state of `workflow`, and its pairs of states joined by ways out, each with their ids in the order of the
/// detail.
fn pairs(workflow: &WorkflowDetail) -> Result<(usize, Vec<Pair>), MapError> {
    let mut index = BTreeMap::new();
    let mut problems = Vec::new();

    for (i, state) in workflow.states.iter().enumerate() {
        let name = state.name.as_str();

        if index.insert(name, i).is_some()
            && !problems.contains(&Problem::Twice {
                state: name.to_owned(),
            })
        {
            problems.push(Problem::Twice {
                state: name.to_owned(),
            });
        }
    }

    let first = index.get(workflow.first.as_str()).copied();

    if first.is_none() {
        problems.push(Problem::First {
            first: workflow.first.clone(),
        });
    }

    let mut pairs: Vec<Pair> = Vec::new();

    for (from, state) in workflow.states.iter().enumerate() {
        for transition in &state.next {
            let Some(&to) = index.get(transition.to.as_str()) else {
                problems.push(Problem::To {
                    from: state.name.clone(),
                    id: transition.id.clone(),
                    to: transition.to.clone(),
                });
                continue;
            };

            match pairs
                .iter_mut()
                .find(|pair| pair.from == from && pair.to == to)
            {
                Some(pair) => pair.ids.push(transition.id.clone()),
                None => pairs.push(Pair {
                    from,
                    to,
                    ids: vec![transition.id.clone()],
                }),
            }
        }
    }

    match first {
        Some(first) if problems.is_empty() => Ok((first, pairs)),
        _ => Err(MapError { problems }),
    }
}

/// The side of the line of `pair`: from the columns when both of its states are on the main line, else the side of
/// the one off it.
fn side(place: &[Place], pair: &Pair) -> Side {
    match (place[pair.from], place[pair.to]) {
        (Place::Column(from), Place::Column(to)) if to == from + 1 => Side::Main,
        (Place::Column(from), Place::Column(to)) if to > from + 1 => Side::Above,
        (Place::Column(_), Place::Column(_)) => Side::Below,
        (Place::Column(_), off) | (off, _) => off.side(),
    }
}

/// The faces that the line of `pair` on `side` leaves and comes into: toward its lane.
fn faces(place: &[Place], pair: &Pair, side: Side) -> [Face; 2] {
    let toward = |state: usize| {
        let on_main = matches!(place[state], Place::Column(_));

        if on_main == (side == Side::Above) {
            Face::Top
        } else {
            Face::Bottom
        }
    };

    match side {
        Side::Main => [Face::Right, Face::Left],
        _ => [toward(pair.from), toward(pair.to)],
    }
}

/// The states at the other end of each line that leaves or comes into `face` of `state`, in the order of `pairs`: the
/// station itself twice for a line that comes back to it.
fn ends_at(pairs: &[Pair], faces: &[[Face; 2]], state: usize, face: Face) -> Vec<usize> {
    pairs
        .iter()
        .zip(faces)
        .flat_map(|(pair, faces)| {
            let from = (pair.from, faces[0]) == (state, face);
            let to = (pair.to, faces[1]) == (state, face);

            [from.then_some(pair.to), to.then_some(pair.from)]
        })
        .flatten()
        .collect()
}

/// The size of each station: its text as measured, widened so that the ports of each face, as `ports_on` counts them,
/// are `PORT_GAP` apart from each other and from its ends.
fn sizes(
    workflow: &WorkflowDetail,
    measure: &impl Fn(&str, Text) -> Size,
    ports_on: &impl Fn(usize, Face) -> usize,
) -> Vec<Size> {
    workflow
        .states
        .iter()
        .enumerate()
        .map(|(state, detail)| {
            let measured = measure(&detail.name, Text::Station);
            let ports = ports_on(state, Face::Top).max(ports_on(state, Face::Bottom));
            // `max` with 0 also turns a NaN, which a measure could give, into 0.
            let room = (ports + 1) as f32 * PORT_GAP;

            Size {
                width: measured.width.max(0.0).max(room),
                height: measured.height.max(0.0),
            }
        })
        .collect()
}

/// The left edge of each station. The main line goes from left to right; then each state off it, in `order`, goes over
/// or under the middle of its neighbours already placed, and those apart after the end of the main line, each settled
/// so that it shares no width with another of its side.
fn lefts(
    pairs: &[Pair],
    faces: &[[Face; 2]],
    place: &[Place],
    main: &[usize],
    order: &[usize],
    sizes: &[Size],
) -> Vec<f32> {
    let mut lefts = vec![0.0; place.len()];
    let mut cursor = MARGIN;

    for &state in main {
        lefts[state] = cursor;
        cursor += sizes[state].width + COLUMN_GAP;
    }

    // The ports of the main line that a station off it avoids, on each face: those of the lines to the states off it,
    // which run outside the others on that face, and so take the middle of its ports, left of them those that go left,
    // right of them those that go right. The others go down only to lanes nearer the main line than those of the
    // station, as their lines are placed first: a port of the station on their x runs along none of them.
    let avoid = |face: Face| -> Vec<f32> {
        main.iter()
            .flat_map(|&state| {
                let others = ends_at(pairs, faces, state, face);
                let centre = |other: usize| lefts[other] + sizes[other].width / 2.0;
                let is_main = |other: usize| matches!(place[other], Place::Column(_));
                let going_left = others
                    .iter()
                    .filter(|&&other| is_main(other) && centre(other) < centre(state))
                    .count();
                let middle = others
                    .iter()
                    .filter(|&&other| !is_main(other) || other == state)
                    .count();

                spread(lefts[state], sizes[state].width, others.len())
                    .skip(going_left)
                    .take(middle)
            })
            .collect()
    };
    let avoid = [avoid(Face::Top), avoid(Face::Bottom)];
    let mut placed: Vec<bool> = place
        .iter()
        .map(|place| matches!(place, Place::Column(_)))
        .collect();
    let mut taken: [Vec<(f32, f32)>; 2] = [Vec::new(), Vec::new()];

    for &state in order {
        let width = sizes[state].width;
        let centres: Vec<f32> = neighbours(pairs, state)
            .filter(|&other| placed[other])
            .map(|other| lefts[other] + sizes[other].width / 2.0)
            .collect();
        let wanted = match place[state] {
            Place::Off(_) if !centres.is_empty() => {
                let low = centres.iter().copied().fold(f32::INFINITY, f32::min);
                let high = centres.iter().copied().fold(f32::NEG_INFINITY, f32::max);

                (low + high - width) / 2.0
            }
            _ => cursor,
        };
        let (side, face) = match place[state].side() {
            Side::Above => (0, Face::Bottom),
            _ => (1, Face::Top),
        };
        let left = settle(
            wanted,
            width,
            ends_at(pairs, faces, state, face).len(),
            &taken[side],
            &avoid[side],
        );

        lefts[state] = left;
        placed[state] = true;
        taken[side].push((left, left + width));
    }

    lefts
}

/// The level of the lane of each line on its side, from 1 nearest the main line, and 0 for a piece of the main line.
///
/// The lines of the main line go first, then those of the states off it, which so run outside them: each from the
/// shortest to the longest, one level past the lanes already placed whose `extents` meet its own. A line inside
/// another runs nearer the main line, and they never cross.
fn levels(place: &[Place], pairs: &[Pair], sides: &[Side], extents: &[(f32, f32)]) -> Vec<u32> {
    let is_off = |line: usize| {
        let pair = &pairs[line];

        !matches!(
            (place[pair.from], place[pair.to]),
            (Place::Column(_), Place::Column(_))
        )
    };
    let mut order: Vec<usize> = (0..pairs.len())
        .filter(|&line| sides[line] != Side::Main)
        .collect();

    order.sort_by(|&a, &b| {
        let width = |line: usize| extents[line].1 - extents[line].0;

        is_off(a)
            .cmp(&is_off(b))
            .then(width(a).total_cmp(&width(b)))
    });

    let mut levels = vec![0; pairs.len()];

    for (placed, &line) in order.iter().enumerate() {
        let (low, high) = extents[line];

        levels[line] = 1 + order[..placed]
            .iter()
            .filter(|&&other| sides[other] == sides[line])
            .filter(|&&other| extents[other].0 <= high && low <= extents[other].1)
            .map(|&other| levels[other])
            .max()
            .unwrap_or(0);
    }

    levels
}

/// The space that `count` lanes take from the main line.
fn lanes(count: u32) -> f32 {
    count as f32 * LANE
}

/// `count` places along a face from `left`, `width` wide, spread evenly, none at its ends.
pub(crate) fn spread(left: f32, width: f32, count: usize) -> impl Iterator<Item = f32> {
    (1..=count).map(move |i| left + width * i as f32 / (count as f32 + 1.0))
}

/// The y of `face` of `rect`, for a face that a lane leaves.
fn face_y(rect: &Rect, face: Face) -> f32 {
    match face {
        Face::Top => rect.top(),
        _ => rect.bottom(),
    }
}

/// The x of the ports of each line that runs in a lane, where it leaves and where it comes in.
///
/// The ports of a face are spread evenly, none at its ends. From left to right: the lines going left, the farthest
/// lane last; the line that comes back to its station; the lines going right, the farthest lane first. So the lines
/// that leave a face never cross near it.
fn ports(pairs: &[Pair], faces: &[[Face; 2]], rects: &[Rect], lane_ys: &[f32]) -> Vec<[f32; 2]> {
    let mut on_face: BTreeMap<(usize, Face), Vec<(usize, usize)>> = BTreeMap::new();

    for (line, pair) in pairs.iter().enumerate() {
        if faces[line][0] == Face::Right {
            continue;
        }

        on_face
            .entry((pair.from, faces[line][0]))
            .or_default()
            .push((line, 0));
        on_face
            .entry((pair.to, faces[line][1]))
            .or_default()
            .push((line, 1));
    }

    let mut ports = vec![[0.0; 2]; pairs.len()];

    for ((state, face), mut ends) in on_face {
        let rect = &rects[state];
        let key = |&(line, end): &(usize, usize)| {
            let other = if end == 0 {
                pairs[line].to
            } else {
                pairs[line].from
            };
            let distance = (lane_ys[line] - face_y(rect, face)).abs();

            match rects[other].centre().x.total_cmp(&rect.centre().x) {
                std::cmp::Ordering::Less => (0, distance),
                std::cmp::Ordering::Equal => (1, end as f32),
                std::cmp::Ordering::Greater => (2, -distance),
            }
        };

        ends.sort_by(|a, b| {
            let (a, b) = (key(a), key(b));

            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });

        let xs = spread(rect.left(), rect.size.width, ends.len());

        for ((line, end), x) in ends.into_iter().zip(xs) {
            ports[line][end] = x;
        }
    }

    ports
}

/// The path of a line on `side` between the boxes `ends`: straight between their facing sides on the main line, else
/// from the port of its first face to its lane, along it, and into the port of its second face.
fn points(
    side: Side,
    ends: [&Rect; 2],
    faces: [Face; 2],
    ports: [f32; 2],
    lane_y: f32,
) -> Vec<Point> {
    let [from, to] = ends;

    if side == Side::Main {
        return vec![
            Point {
                x: from.right(),
                y: lane_y,
            },
            Point {
                x: to.left(),
                y: lane_y,
            },
        ];
    }

    let [from_x, to_x] = ports;

    vec![
        Point {
            x: from_x,
            y: face_y(from, faces[0]),
        },
        Point {
            x: from_x,
            y: lane_y,
        },
        Point { x: to_x, y: lane_y },
        Point {
            x: to_x,
            y: face_y(to, faces[1]),
        },
    ]
}
