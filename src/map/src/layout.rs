//! The places of the stations and the paths of the lines of a map.
//!
//! The states of the main line are columns, from left to right, on one row; the others, in this first layout, on a
//! row below, after its end. A line between two neighbours of the main line is a straight piece of it. Each other
//! line leaves a face of its station by a port, runs in a lane of its band, and comes into a port of the other: a skip
//! runs above the main line, a way back below it, and a line to or from a station off it between the two rows, or
//! under the second when both of its ends are off it. Within a band, a skyline gives the lanes: the shorter lines run
//! nearer the stations, so that nested lines never cross.

use std::collections::BTreeMap;

use flow_api::WorkflowDetail;

use crate::{
    error::{MapError, Problem},
    geometry::{Point, Rect, Size},
    main_line::main_line,
    words::words,
};

/// How round the corners of the lines are, which the UI draws.
const RADIUS: f32 = 16.0;

/// The least space between two ports of a face: a line that leaves and comes back to its station turns twice there.
const PORT_GAP: f32 = 2.0 * RADIUS;

/// The space between a row of stations and its first lane, and between two lanes.
const LANE: f32 = 36.0;

/// The space between two stations of a row.
const COLUMN_GAP: f32 = 64.0;

/// The space around the map.
const MARGIN: f32 = 24.0;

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

/// Where a line runs, from the main line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// On the main line, between two neighbours.
    Main,
    /// Above it: a way forward that skips states.
    Above,
    /// Below it: a way back, or to or from a station off the main line.
    Below,
}

/// Where the lane of a line runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Band {
    /// On the main line itself, with no lane.
    Main,
    /// Above the main line.
    Above,
    /// Between the main line and the row below.
    Near,
    /// Under the row below.
    Far,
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
struct Pair {
    from: usize,
    to: usize,
    ids: Vec<String>,
}

/// Lays out `workflow` as a metro map. `measure` gives the size of the box of a text as the UI draws it, with its
/// padding and its border: the layout places and spaces the boxes, and knows no font.
///
/// The same workflow and the same measures always give the same map.
///
/// # Errors
///
/// When the first state or a way out names no state, with each of them.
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
    let mut column = vec![None; count];

    for (i, &state) in main.iter().enumerate() {
        column[state] = Some(i);
    }

    let off: Vec<usize> = (0..count)
        .filter(|&state| column[state].is_none())
        .collect();
    let bands: Vec<Band> = pairs.iter().map(|pair| band(&column, pair)).collect();
    let faces: Vec<[Face; 2]> = pairs
        .iter()
        .zip(&bands)
        .map(|(pair, &band)| faces(&column, pair, band))
        .collect();
    let sizes = sizes(workflow, &measure, &pairs, &faces);

    let mut lefts = vec![0.0; count];
    let mut cursor = MARGIN;

    for &state in main.iter().chain(&off) {
        lefts[state] = cursor;
        cursor += sizes[state].width + COLUMN_GAP;
    }

    let centres: Vec<f32> = (0..count)
        .map(|state| lefts[state] + sizes[state].width / 2.0)
        .collect();
    let levels = levels(&pairs, &bands, &centres);
    let deepest = |band: Band| {
        (0..pairs.len())
            .filter(|&line| bands[line] == band)
            .map(|line| levels[line])
            .max()
            .unwrap_or(0)
    };
    let tallest = |states: &[usize]| {
        states
            .iter()
            .map(|&state| sizes[state].height)
            .fold(0.0, f32::max)
    };

    let main_top = MARGIN + lanes(deepest(Band::Above));
    let main_bottom = main_top + tallest(&main);
    let off_top = main_bottom + lanes(deepest(Band::Near) + 1);
    let off_bottom = off_top + tallest(&off);
    let bottom = if off.is_empty() {
        main_bottom + lanes(deepest(Band::Near))
    } else {
        off_bottom + lanes(deepest(Band::Far))
    };

    let rects: Vec<Rect> = (0..count)
        .map(|state| {
            let middle = match column[state] {
                Some(_) => (main_top + main_bottom) / 2.0,
                None => (off_top + off_bottom) / 2.0,
            };

            Rect {
                top_left: Point {
                    x: lefts[state],
                    y: middle - sizes[state].height / 2.0,
                },
                size: sizes[state],
            }
        })
        .collect();
    let lane_ys: Vec<f32> = bands
        .iter()
        .zip(&levels)
        .map(|(band, &level)| match band {
            Band::Main => (main_top + main_bottom) / 2.0,
            Band::Above => main_top - lanes(level),
            Band::Near => main_bottom + lanes(level),
            Band::Far => off_bottom + lanes(level),
        })
        .collect();
    let ports = ports(&pairs, &faces, &rects, &lane_ys);

    let lines: Vec<Line> = pairs
        .iter()
        .enumerate()
        .map(|(line, pair)| {
            let (from, to) = (&rects[pair.from], &rects[pair.to]);
            let points = points(
                bands[line],
                [from, to],
                faces[line],
                ports[line],
                lane_ys[line],
            );

            Line {
                from: workflow.states[pair.from].name.clone(),
                to: workflow.states[pair.to].name.clone(),
                ids: pair.ids.clone(),
                side: match bands[line] {
                    Band::Main => Side::Main,
                    Band::Above => Side::Above,
                    Band::Near | Band::Far => Side::Below,
                },
                points,
            }
        })
        .collect();

    let names = |states: &[usize]| -> Vec<&str> {
        states
            .iter()
            .map(|&state| workflow.states[state].name.as_str())
            .collect()
    };
    let words = words(&workflow.name, &names(&main), &names(&off), &lines);

    Ok(Map {
        size: Size {
            width: cursor - COLUMN_GAP + MARGIN,
            height: bottom + MARGIN,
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
/// detail: a state named twice is the first of that name.
fn pairs(workflow: &WorkflowDetail) -> Result<(usize, Vec<Pair>), MapError> {
    let mut index = BTreeMap::new();

    for (i, state) in workflow.states.iter().enumerate() {
        index.entry(state.name.as_str()).or_insert(i);
    }

    let mut problems = Vec::new();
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

/// The band of the line of `pair`, from the columns of the main line.
fn band(column: &[Option<usize>], pair: &Pair) -> Band {
    match (column[pair.from], column[pair.to]) {
        (Some(from), Some(to)) if to == from + 1 => Band::Main,
        (Some(from), Some(to)) if to > from + 1 => Band::Above,
        (Some(_), Some(_)) => Band::Near,
        (None, None) => Band::Far,
        _ => Band::Near,
    }
}

/// The faces that the line of `pair` leaves and comes into, in `band`: toward its lane.
fn faces(column: &[Option<usize>], pair: &Pair, band: Band) -> [Face; 2] {
    let near = |state: usize| match column[state] {
        Some(_) => Face::Bottom,
        None => Face::Top,
    };

    match band {
        Band::Main => [Face::Right, Face::Left],
        Band::Above => [Face::Top, Face::Top],
        Band::Near => [near(pair.from), near(pair.to)],
        Band::Far => [Face::Bottom, Face::Bottom],
    }
}

/// The size of each station: its text as measured, widened so that the ports of each face are `PORT_GAP` apart from
/// each other and from its ends.
fn sizes(
    workflow: &WorkflowDetail,
    measure: &impl Fn(&str, Text) -> Size,
    pairs: &[Pair],
    faces: &[[Face; 2]],
) -> Vec<Size> {
    let ports_on = |state: usize, face: Face| {
        pairs
            .iter()
            .zip(faces)
            .flat_map(|(pair, faces)| [(pair.from, faces[0]), (pair.to, faces[1])])
            .filter(|&end| end == (state, face))
            .count()
    };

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

/// The level of the lane of each line in its band, from 1 nearest the stations, and 0 for a line of the main line.
///
/// The lines go from the shortest to the longest, each one level past the lanes already placed whose span meets its
/// own: a line inside another runs nearer the stations, and they never cross.
fn levels(pairs: &[Pair], bands: &[Band], centres: &[f32]) -> Vec<u32> {
    let span = |line: usize| {
        let (from, to) = (centres[pairs[line].from], centres[pairs[line].to]);

        (from.min(to), from.max(to))
    };
    let mut order: Vec<usize> = (0..pairs.len())
        .filter(|&line| bands[line] != Band::Main)
        .collect();

    order.sort_by(|&a, &b| {
        let (a, b) = (span(a), span(b));

        (a.1 - a.0).total_cmp(&(b.1 - b.0))
    });

    let mut levels = vec![0; pairs.len()];

    for (placed, &line) in order.iter().enumerate() {
        let (low, high) = span(line);

        levels[line] = 1 + order[..placed]
            .iter()
            .filter(|&&other| bands[other] == bands[line])
            .filter(|&&other| {
                let (other_low, other_high) = span(other);

                other_low <= high && low <= other_high
            })
            .map(|&other| levels[other])
            .max()
            .unwrap_or(0);
    }

    levels
}

/// The space that `count` lanes take from a row of stations.
fn lanes(count: u32) -> f32 {
    count as f32 * LANE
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

        let count = ends.len() as f32;

        for (i, (line, end)) in ends.into_iter().enumerate() {
            ports[line][end] = rect.left() + rect.size.width * (i as f32 + 1.0) / (count + 1.0);
        }
    }

    ports
}

/// The path of a line in `band` between the boxes `ends`: straight between their facing sides on the main line, else
/// from the port of its first face to its lane, along it, and into the port of its second face.
fn points(
    band: Band,
    ends: [&Rect; 2],
    faces: [Face; 2],
    ports: [f32; 2],
    lane_y: f32,
) -> Vec<Point> {
    let [from, to] = ends;

    if band == Band::Main {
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
