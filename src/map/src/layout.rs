//! The places of the stations and the paths of the lines of a map.
//!
//! The states of the main line are columns, from left to right, on one row. A line between two neighbours of the
//! main line is a straight piece of it. Each other line leaves a face of its station by a port, runs in a lane on its
//! side of the main line, and comes into a port of the other: a skip runs above the main line, a way back below it,
//! and a line to or from a state off it on the side of that state. On each side, a skyline gives the lanes: the lines
//! of the main line first, then those of the states off it, each from the shortest to the longest, so that nested
//! lines never cross. Then each state off the line goes beyond every lane over its own width, its lines coming into
//! its face toward the main line.
//!
//! The tasks that the task of a state may ask are stops, in a column on the left of its station, one block with it:
//! the columns widen the gaps of the row, and the skyline takes their boxes as it takes the lanes.

use std::collections::BTreeMap;

use flow_api::WorkflowDetail;

use crate::{
    error::{MapError, Problem},
    geometry::{Point, Rect, Size},
    main_line::main_line,
    off_line::{Place, Places, neighbours, places, settle},
    stops::Stops,
    words::words,
};

/// How round the corners of the lines are, which the UI draws.
pub(crate) const RADIUS: f32 = 16.0;

/// The least space between two ports of a face: a line that leaves and comes back to its station turns twice there.
pub(crate) const PORT_GAP: f32 = 2.0 * RADIUS;

/// The space between a row of stations and its first lane, and between two lanes.
const LANE: f32 = 36.0;

/// The space between two stations of a row.
pub(crate) const COLUMN_GAP: f32 = 64.0;

/// The space around the map.
pub(crate) const MARGIN: f32 = 24.0;

/// The largest side of a box that a measure may give: far above any text, it keeps the sums of the layout exact
/// enough to move a station by a pixel.
const LARGEST: f32 = 1e5;

/// What a text of the map is, which the UI measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Text {
    /// The name of a state, in its station.
    Station,
    /// The name of a task that the task of a state may ask, in its stop.
    Stop,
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
    /// A stop for each task that the task of a state may ask, by state in the order of the detail, then in the order
    /// of its asks.
    pub stops: Vec<Stop>,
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

/// A task that the task of a state may ask, beside the station of the state.
#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    /// The state whose task asks.
    pub state: String,
    /// The task asked.
    pub task: String,
    /// Its box, in a column on the left of the station.
    pub at: Rect,
    /// The path that ties it to its station, which the UI draws dotted: from the middle of its right face, straight
    /// into the left face of the station, or through one corner into a port of its top or bottom face.
    pub tie: Vec<Point>,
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
/// When two states have the same name, when the first state or a way out names no state, when the task of a state or
/// a task that it asks names no task, or when `measure` gives a size that is not a number, negative or over 100000:
/// with each of them.
pub fn lay_out(
    workflow: &WorkflowDetail,
    measure: impl Fn(&str, Text) -> Size,
) -> Result<Map, MapError> {
    let Read {
        first,
        pairs,
        measured,
        asked,
    } = read(workflow, &measure)?;
    let count = workflow.states.len();
    let mut next = vec![Vec::new(); count];

    for pair in &pairs {
        next[pair.from].push(pair.to);
    }

    let main = main_line(&next, first);
    let Places {
        place,
        order,
        entered,
    } = places(&pairs, &main, count);
    let sides: Vec<Side> = pairs.iter().map(|pair| side(&place, pair)).collect();
    let faces: Vec<[Face; 2]> = pairs
        .iter()
        .zip(&sides)
        .map(|(pair, &side)| faces(&place, pair, side))
        .collect();
    let stops: Vec<Stops> = asked
        .into_iter()
        .enumerate()
        .map(|(state, asked)| Stops::new(asked, measured[state].height, state == first))
        .collect();
    let ports_on = |state: usize, face: Face| {
        ties_on(&stops[state], face) + ends_at(&pairs, &faces, state, face).len()
    };
    let sizes = sizes(&measured, &ports_on);
    let lefts = lefts(&pairs, &faces, &place, &main, &order, &sizes, &stops);
    let extents: Vec<(f32, f32)> = pairs
        .iter()
        .map(|pair| {
            let ends = [pair.from, pair.to];
            let left = ends.map(|state| lefts[state]);
            let right = ends.map(|state| lefts[state] + sizes[state].width);

            (left[0].min(left[1]), right[0].max(right[1]))
        })
        .collect();
    let reach: Vec<(f32, f32)> = (0..count)
        .map(|state| stops[state].reach(sizes[state].height))
        .collect();
    let block = |state: usize| {
        (
            lefts[state] - stops[state].extra(),
            lefts[state] + sizes[state].width,
        )
    };

    // The main row is centred on y 0 until the end, its faces half its height from it.
    let half = main
        .iter()
        .map(|&state| sizes[state].height)
        .fold(0.0, f32::max)
        / 2.0;
    let mut skyline = Skyline(
        main.iter()
            .flat_map(|&state| {
                [
                    (Side::Above, block(state), -half - reach[state].0),
                    (Side::Below, block(state), reach[state].1 - half),
                ]
            })
            .collect(),
    );
    let stations: Vec<(f32, f32)> = (0..count)
        .map(|state| (lefts[state], lefts[state] + sizes[state].width))
        .collect();
    let distances = distances(&place, &pairs, &sides, &extents, &stations, &mut skyline);

    // Each station off the main line, with its stops, goes past every lane and every box of its side over its block.
    let centres_y: Vec<f32> = (0..count)
        .map(|state| {
            let side = place[state].side();
            let depth = LANE + skyline.over(side, block(state));

            match side {
                Side::Main => 0.0,
                Side::Above => -half - depth - reach[state].1,
                Side::Below => half + depth - reach[state].0,
            }
        })
        .collect();
    let lanes_y: Vec<f32> = sides
        .iter()
        .zip(&distances)
        .map(|(side, &distance)| match side {
            Side::Main => 0.0,
            Side::Above => -half - distance,
            Side::Below => half + distance,
        })
        .collect();
    let top = (0..count)
        .map(|state| centres_y[state] + reach[state].0)
        .chain(lanes_y.iter().copied())
        .fold(f32::INFINITY, f32::min);
    let bottom = (0..count)
        .map(|state| centres_y[state] + reach[state].1)
        .chain(lanes_y.iter().copied())
        .fold(f32::NEG_INFINITY, f32::max);
    let middle = MARGIN - top;

    let rects: Vec<Rect> = (0..count)
        .map(|state| Rect {
            top_left: Point {
                x: lefts[state],
                y: middle + centres_y[state] - sizes[state].height / 2.0,
            },
            size: sizes[state],
        })
        .collect();
    let lane_ys: Vec<f32> = lanes_y.iter().map(|y| middle + y).collect();
    let mut ports = ports(&pairs, &faces, &rects, &lane_ys, &stops);

    untangle(&mut ports, &pairs, &sides, &faces, &rects, &lane_ys);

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
    let placed_stops: Vec<Stop> = (0..count)
        .flat_map(|state| {
            let placed = stops[state].place(
                &rects[state],
                ports_on(state, Face::Top),
                ports_on(state, Face::Bottom),
            );

            stops[state]
                .tasks
                .iter()
                .zip(placed)
                .map(move |(task, (at, tie))| Stop {
                    state: workflow.states[state].name.clone(),
                    task: task.clone(),
                    at,
                    tie,
                })
        })
        .collect();
    let centres: Vec<f32> = rects.iter().map(|rect| rect.centre().x).collect();
    let words = words(workflow, &place, &entered, &centres, &pairs, &sides, &stops);

    Ok(Map {
        size: Size {
            width: rects.iter().map(Rect::right).fold(0.0, f32::max) + MARGIN,
            height: middle + bottom + MARGIN,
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
        stops: placed_stops,
        words,
    })
}

/// What a detail gives the layout, once checked.
#[derive(Debug)]
struct Read {
    /// The first state.
    first: usize,
    /// The pairs of states joined by ways out, each with their ids, in the order of the detail.
    pairs: Vec<Pair>,
    /// The size of each station, as the measure gives it.
    measured: Vec<Size>,
    /// The tasks that the task of each state may ask, in the order of its asks, each with the size of its stop.
    asked: Vec<Vec<(String, Size)>>,
}

/// Adds `problem` to `problems`, unless it is there already: a name wrong in two places is said once.
fn add(problems: &mut Vec<Problem>, problem: Problem) {
    if !problems.contains(&problem) {
        problems.push(problem);
    }
}

/// What `workflow` gives the layout, with the sizes that `measure` gives its texts: each of its problems, else.
fn read(
    workflow: &WorkflowDetail,
    measure: &impl Fn(&str, Text) -> Size,
) -> Result<Read, MapError> {
    let mut index = BTreeMap::new();
    let mut problems = Vec::new();

    for (i, state) in workflow.states.iter().enumerate() {
        let name = state.name.as_str();

        if index.insert(name, i).is_some() {
            add(
                &mut problems,
                Problem::Twice {
                    state: name.to_owned(),
                },
            );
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

    let sized = |text: &str, kind: Text, problems: &mut Vec<Problem>| {
        let size = measure(text, kind);
        let is_right = |side: f32| side.is_finite() && (0.0..=LARGEST).contains(&side);

        if !is_right(size.width) || !is_right(size.height) {
            add(
                problems,
                Problem::Size {
                    text: text.to_owned(),
                },
            );
        }

        size
    };
    let measured: Vec<Size> = workflow
        .states
        .iter()
        .map(|state| sized(&state.name, Text::Station, &mut problems))
        .collect();
    let mut asked = Vec::new();

    for state in &workflow.states {
        let mut stops = Vec::new();
        let task = state
            .task
            .as_ref()
            .map(|name| (name, workflow.tasks.iter().find(|task| &task.name == name)));

        match task {
            None => {}
            Some((name, None)) => add(
                &mut problems,
                Problem::Task {
                    state: state.name.clone(),
                    task: name.clone(),
                },
            ),
            Some((name, Some(task))) => {
                for ask in &task.asks {
                    if workflow.tasks.iter().any(|task| task.name == ask.task) {
                        stops.push((
                            ask.task.clone(),
                            sized(&ask.task, Text::Stop, &mut problems),
                        ));
                    } else {
                        add(
                            &mut problems,
                            Problem::Asked {
                                task: name.clone(),
                                asked: ask.task.clone(),
                            },
                        );
                    }
                }
            }
        }

        asked.push(stops);
    }

    match first {
        Some(first) if problems.is_empty() => Ok(Read {
            first,
            pairs,
            measured,
            asked,
        }),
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

/// The other end of each line that leaves or comes into `face` of `state`, as its state and its face, in the order of
/// `pairs`: the station itself twice for a line that comes back to it.
fn ends_at(pairs: &[Pair], faces: &[[Face; 2]], state: usize, face: Face) -> Vec<(usize, Face)> {
    pairs
        .iter()
        .zip(faces)
        .flat_map(|(pair, faces)| {
            let from = (pair.from, faces[0]) == (state, face);
            let to = (pair.to, faces[1]) == (state, face);

            [
                from.then_some((pair.to, faces[1])),
                to.then_some((pair.from, faces[0])),
            ]
        })
        .flatten()
        .collect()
}

/// The size of each station: its text as `measured`, widened so that the ports of each face, as `ports_on` counts
/// them, are `PORT_GAP` apart from each other and from its ends.
fn sizes(measured: &[Size], ports_on: &impl Fn(usize, Face) -> usize) -> Vec<Size> {
    measured
        .iter()
        .enumerate()
        .map(|(state, measured)| {
            let ports = ports_on(state, Face::Top).max(ports_on(state, Face::Bottom));

            Size {
                width: measured.width.max((ports + 1) as f32 * PORT_GAP),
                height: measured.height,
            }
        })
        .collect()
}

/// How many ties of `stops` come into `face` of their station, a face that lanes leave: they take its first ports.
fn ties_on(stops: &Stops, face: Face) -> usize {
    let [top, _, bottom] = stops.ties();

    match face {
        Face::Top => top,
        Face::Bottom => bottom,
        _ => 0,
    }
}

/// The left edge of each station. The main line goes from left to right, each station after its column of `stops`;
/// then each state off it, in `order`, goes over or under the middle of its neighbours already placed, and those apart
/// after the end of the main line, each settled with its stops so that its block shares no width with another of its
/// side.
fn lefts(
    pairs: &[Pair],
    faces: &[[Face; 2]],
    place: &[Place],
    main: &[usize],
    order: &[usize],
    sizes: &[Size],
    stops: &[Stops],
) -> Vec<f32> {
    let mut lefts = vec![0.0; place.len()];
    let mut cursor = MARGIN;

    for &state in main {
        cursor += stops[state].extra();
        lefts[state] = cursor;
        cursor += sizes[state].width + COLUMN_GAP;
    }

    // The ports of the main line that a station off it avoids, on each face: those of the lines to the states off it,
    // which run outside the others on that face, and so take the middle of its ports, after those of its ties. The
    // others go down only to lanes nearer the main line than those of the station, as their lines are placed first:
    // a port of the station on their x runs along none of them.
    let middle = |state: usize, face: Face| {
        lanes_middle(
            lefts[state],
            sizes[state].width,
            ties_on(&stops[state], face),
            ends_at(pairs, faces, state, face).len(),
        )
    };
    let avoid = |face: Face| -> Vec<f32> {
        main.iter()
            .flat_map(|&state| {
                let here = (middle(state, face), state);
                let ways: Vec<Way> = ends_at(pairs, faces, state, face)
                    .into_iter()
                    .map(|(other, other_face)| match place[other] {
                        Place::Column(_) => way(here, (middle(other, other_face), other), 0.0),
                        _ => Way::Middle,
                    })
                    .collect();
                let order = slots(&ways);
                let ties = ties_on(&stops[state], face);

                spread(lefts[state], sizes[state].width, ties + ways.len())
                    .skip(ties)
                    .zip(order)
                    .filter(move |&(_, end)| ways[end] == Way::Middle)
                    .map(|(x, _)| x)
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
        let (width, extra) = (sizes[state].width, stops[state].extra());
        let centres: Vec<f32> = neighbours(pairs, state)
            .filter(|&other| placed[other])
            .map(|other| lefts[other] + sizes[other].width / 2.0)
            .collect();
        let wanted = match place[state] {
            Place::Off(_) if !centres.is_empty() => {
                let low = centres.iter().copied().fold(f32::INFINITY, f32::min);
                let high = centres.iter().copied().fold(f32::NEG_INFINITY, f32::max);

                (low + high - width) / 2.0 - extra
            }
            _ => cursor,
        };
        let (side, face) = match place[state].side() {
            Side::Above => (0, Face::Bottom),
            _ => (1, Face::Top),
        };
        let ties = ties_on(&stops[state], face);
        let ports: Vec<f32> = spread(
            extra,
            width,
            ties + ends_at(pairs, faces, state, face).len(),
        )
        .skip(ties)
        .collect();
        let block = settle(wanted, extra + width, &ports, &taken[side], &avoid[side]);

        lefts[state] = block + extra;
        placed[state] = true;
        taken[side].push((block, block + extra + width));
    }

    lefts
}

/// What stands on each side of the main line: boxes and lanes, each with its span and how far it reaches from the
/// main line.
#[derive(Debug)]
struct Skyline(Vec<(Side, (f32, f32), f32)>);

impl Skyline {
    /// How far the skyline of `side` reaches over the span from `low` to `high`, edges included: 0 where nothing
    /// stands.
    fn over(&self, side: Side, (low, high): (f32, f32)) -> f32 {
        self.0
            .iter()
            .filter(|&&(other_side, (other_low, other_high), _)| {
                other_side == side && other_low <= high && low <= other_high
            })
            .map(|&(_, _, reach)| reach)
            .fold(0.0, f32::max)
    }
}

/// How far the lane of each line is from the main line, on its side: 0 for a piece of the main line.
///
/// The lines of the main line go first, then those of the states off it, which so run outside them: each from the
/// shortest to the longest, `LANE` past what the `skyline` holds over its extent, its stops and the lanes already
/// placed, to which it adds its own. A line inside another runs nearer the main line, and they never cross.
///
/// A station off the line goes beyond every lane over it, so the line from the main line into it must run beyond
/// those lanes too, or its vertical would cross them. So such a line waits for each other one, on its side, that
/// covers its station off the line, the `stations` given as their left and right edges: whose station off the line
/// is another, and whose lane runs over that station between its own two stations; or over the station of the main
/// line too, where the port of the other may land, when the two share it. The next line is the first, in the order
/// above, that waits for none; when each line left waits for another, as when two lines cover each other's stations,
/// one on a cycle of them. A line from a station of the main line to the nearer of two others so takes the outer lane,
/// and with it the outer port of that station, as `slots` orders the ports of a face by their lanes.
fn distances(
    place: &[Place],
    pairs: &[Pair],
    sides: &[Side],
    extents: &[(f32, f32)],
    stations: &[(f32, f32)],
    skyline: &mut Skyline,
) -> Vec<f32> {
    let is_off = |state: usize| !matches!(place[state], Place::Column(_));
    let ends = |line: usize| [pairs[line].from, pairs[line].to];
    let mut order: Vec<usize> = (0..pairs.len())
        .filter(|&line| sides[line] != Side::Main)
        .collect();

    order.sort_by(|&a, &b| {
        let width = |line: usize| extents[line].1 - extents[line].0;
        let has_off = |line: usize| ends(line).into_iter().any(is_off);

        has_off(a)
            .cmp(&has_off(b))
            .then(width(a).total_cmp(&width(b)))
    });

    // A line between a station of the main line and one off it, as `(main, off)`.
    let split = |line: usize| match ends(line).map(is_off) {
        [false, true] => Some((pairs[line].from, pairs[line].to)),
        [true, false] => Some((pairs[line].to, pairs[line].from)),
        _ => None,
    };
    let covers = |over: usize, under: usize| {
        let (Some((main, off)), Some((under_main, under_off))) = (split(over), split(under)) else {
            return false;
        };
        let ((main_left, main_right), (off_left, off_right)) = (stations[main], stations[off]);
        let shared = under_main == main;
        let (low, high) = if off_left + off_right < main_left + main_right {
            (off_right, if shared { main_right } else { main_left })
        } else {
            (if shared { main_left } else { main_right }, off_left)
        };

        sides[over] == sides[under]
            && under_off != off
            && low < high
            && stations[under_off].0 < high
            && low < stations[under_off].1
    };
    // `covering[i][j]`: the `i`th line of the order covers the `j`th.
    let covering: Vec<Vec<bool>> = order
        .iter()
        .map(|&over| order.iter().map(|&under| covers(over, under)).collect())
        .collect();
    let mut waits: Vec<usize> = (0..order.len())
        .map(|under| {
            (0..order.len())
                .filter(|&over| covering[over][under])
                .count()
        })
        .collect();
    let mut done = vec![false; order.len()];
    let mut distances = vec![0.0; pairs.len()];

    for _ in 0..order.len() {
        let left = |under: usize| (0..order.len()).find(|&i| !done[i] && covering[i][under]);
        let next = (0..order.len())
            .find(|&i| !done[i] && waits[i] == 0)
            .unwrap_or_else(|| {
                // Each line left waits for another left: from the first, go to the first that it waits for, until a
                // line comes again, which is on a cycle.
                let mut seen = vec![false; order.len()];
                let mut at = (0..order.len())
                    .find(|&i| !done[i])
                    .expect("a line is left while fewer than all have been taken");

                while !seen[at] {
                    seen[at] = true;
                    at = left(at).expect("each line left waits for another left");
                }

                at
            });
        let line = order[next];

        done[next] = true;

        for under in 0..order.len() {
            if !done[under] && covering[next][under] {
                waits[under] -= 1;
            }
        }

        distances[line] = LANE + skyline.over(sides[line], extents[line]);
        skyline
            .0
            .push((sides[line], extents[line], distances[line]));
    }

    distances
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

/// The x of the ports of each line that runs in a lane, where it leaves and where it comes in: spread evenly on each
/// face, none at its ends, after those of the ties of its `stops`, in the order of `slots`.
fn ports(
    pairs: &[Pair],
    faces: &[[Face; 2]],
    rects: &[Rect],
    lane_ys: &[f32],
    stops: &[Stops],
) -> Vec<[f32; 2]> {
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

    let middle = |state: usize, face: Face| {
        let rect = &rects[state];
        let lanes = on_face.get(&(state, face)).map_or(0, Vec::len);

        lanes_middle(
            rect.left(),
            rect.size.width,
            ties_on(&stops[state], face),
            lanes,
        )
    };

    for ((state, face), ends) in &on_face {
        let (state, face) = (*state, *face);
        let rect = &rects[state];
        let here = (middle(state, face), state);
        let ways: Vec<Way> = ends
            .iter()
            .map(|&(line, end)| {
                let (other, other_face) = if end == 0 {
                    (pairs[line].to, faces[line][1])
                } else {
                    (pairs[line].from, faces[line][0])
                };

                way(
                    here,
                    (middle(other, other_face), other),
                    (lane_ys[line] - face_y(rect, face)).abs(),
                )
            })
            .collect();
        let ties = ties_on(&stops[state], face);
        let xs = spread(rect.left(), rect.size.width, ties + ends.len()).skip(ties);

        for (end, x) in slots(&ways).into_iter().zip(xs) {
            let (line, which) = ends[end];

            ports[line][which] = x;
        }
    }

    ports
}

/// Gives the two lines between two stations on the same faces, one each way, their two ports on each face so that
/// they do not cross. Each face keeps its ports, and the other lines theirs: only which of the two lines takes which
/// of the pair's two ports changes, on each face.
///
/// The order of a face guesses where the other end of each line lands, and the two faces of the pair may overlap in
/// x: so the pair is decided from where its ports land. Of the four assignments, the first under which the two do not
/// cross is taken, and one always exists. When the two faces face each other, with the ports `a < b` on one and
/// `c < d` on the other, the line whose lane is farther from the first face takes `a` and `c` when `d > a`, else `b`
/// and `d`: one of the two holds, as `d <= a` and `c >= b` would give `c >= b > a >= d > c`. When they face the same
/// way, their lanes beyond both, the line with the outer lane takes the outer ports, and the other runs inside it.
fn untangle(
    ports: &mut [[f32; 2]],
    pairs: &[Pair],
    sides: &[Side],
    faces: &[[Face; 2]],
    rects: &[Rect],
    lane_ys: &[f32],
) {
    for one in 0..pairs.len() {
        let pair = &pairs[one];
        let Some(two) = (one + 1..pairs.len()).find(|&two| {
            pairs[two].from == pair.to
                && pairs[two].to == pair.from
                && faces[two] == [faces[one][1], faces[one][0]]
        }) else {
            continue;
        };

        if sides[one] == Side::Main {
            continue;
        }

        let path = |line: usize, at: [f32; 2]| {
            let pair = &pairs[line];

            points(
                sides[line],
                [&rects[pair.from], &rects[pair.to]],
                faces[line],
                at,
                lane_ys[line],
            )
        };
        // The pair's ports on the face of `one`'s first station, then on the other's.
        let first = [ports[one][0], ports[two][1]];
        let second = [ports[one][1], ports[two][0]];

        for (swap_first, swap_second) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            let [one_first, two_first] = if swap_first {
                [first[1], first[0]]
            } else {
                first
            };
            let [one_second, two_second] = if swap_second {
                [second[1], second[0]]
            } else {
                second
            };

            if !crosses(
                &path(one, [one_first, one_second]),
                &path(two, [two_second, two_first]),
            ) {
                ports[one] = [one_first, one_second];
                ports[two] = [two_second, two_first];
                break;
            }
        }
    }
}

/// Whether two paths of right angles cross: a horizontal piece of one passes through a vertical piece of the other,
/// strictly inside both.
fn crosses(one: &[Point], two: &[Point]) -> bool {
    let through = |horizontal: [Point; 2], vertical: [Point; 2]| {
        let inside = |value: f32, ends: [f32; 2]| {
            value > ends[0].min(ends[1]) && value < ends[0].max(ends[1])
        };

        horizontal[0].y == horizontal[1].y
            && vertical[0].x == vertical[1].x
            && inside(vertical[0].x, [horizontal[0].x, horizontal[1].x])
            && inside(horizontal[0].y, [vertical[0].y, vertical[1].y])
    };

    one.windows(2).any(|a| {
        two.windows(2).any(|b| {
            let (a, b) = ([a[0], a[1]], [b[0], b[1]]);

            through(a, b) || through(b, a)
        })
    })
}

/// Which way a line goes from a face, which orders its port among those of the face.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    /// Toward a station on the left, its lane this far from the face.
    Left(f32),
    /// Back to its own station, or, before the lanes, toward a station not placed yet: between the others.
    Middle,
    /// Toward a station on the right, its lane this far from the face.
    Right(f32),
}

/// The way from a face of a station to the face of another at the other end of a line, each given as where its lanes
/// leave, the middle of its ports after those of its ties, and its station. Its lane is `distance` from the face. It
/// only guesses where the other end lands, which orders the ports of a face: `untangle` decides the two lines between
/// the same stations.
fn way(here: (f32, usize), other: (f32, usize), distance: f32) -> Way {
    if other.1 == here.1 {
        return Way::Middle;
    }

    if other.0 < here.0 {
        Way::Left(distance)
    } else {
        Way::Right(distance)
    }
}

/// Where the lanes leave a face from `left`, `width` wide, with `ties` then `lanes` ports: the middle of the ports of
/// its lanes, which come after those of its ties.
fn lanes_middle(left: f32, width: f32, ties: usize, lanes: usize) -> f32 {
    let (first, last) = (ties + 1, ties + lanes);

    left + width * (first + last) as f32 / 2.0 / (ties + lanes + 1) as f32
}

/// The order of the ports of a face, from left to right, as indices of its `ways`: the lines going left, the farthest
/// lane last; those in the middle, in their order; the lines going right, the farthest lane first. So the lines that
/// leave a face never cross near it.
fn slots(ways: &[Way]) -> Vec<usize> {
    let key = |way: Way| match way {
        Way::Left(distance) => (0, distance),
        Way::Middle => (1, 0.0),
        Way::Right(distance) => (2, -distance),
    };
    let mut order: Vec<usize> = (0..ways.len()).collect();

    order.sort_by(|&a, &b| {
        let (a, b) = (key(ways[a]), key(ways[b]));

        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    });

    order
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
