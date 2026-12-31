//! The map of each workflow of `workflows/`, and of made-up ones, some at random: each is checked by `check`, the same
//! way.
//!
//! With `FLOW_MAP_SVG=<folder>`, the map of each workflow of `workflows/` is written there as an SVG, to look at.
//! `FLOW_SEED=<seed>` lays out the made-up workflow of one seed only.

use std::{fs, path::Path};

use flow_api::{WorkflowAsk, WorkflowDetail, WorkflowState, WorkflowTask, WorkflowTransition};
use flow_core::Workflow;
use flow_map::{Map, MapError, Point, Problem, Rect, Side, Size, Text, lay_out};
use flow_test::Draw;

/// A measure of the boxes, as a UI with a fixed font would give it.
fn measure(text: &str, _: Text) -> Size {
    Size {
        width: text.chars().count() as f32 * 9.0 + 28.0,
        height: 38.0,
    }
}

/// How far two numbers may be apart and still be the same, after the divisions of the layout.
const EPSILON: f32 = 1e-3;

/// A segment of a line: its two ends.
type Segment = (Point, Point);

/// A route of the map, a line or the tie of a stop, as `check` follows it.
struct Route {
    /// What it is, to say a problem.
    name: String,
    /// Its points.
    points: Vec<Point>,
    /// The box that it leaves, and the one that it comes into, as indices of the boxes of `check`.
    ends: [usize; 2],
    /// Whether it ties a stop.
    is_tie: bool,
}

impl Route {
    /// Its segments, in order.
    fn segments(&self) -> Vec<Segment> {
        self.points
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .collect()
    }
}

/// How long two segments run along each other: 0 when they are not on one line.
fn shared((a, b): Segment, (c, d): Segment) -> f32 {
    if (a.x - b.x).abs() < EPSILON && (c.x - d.x).abs() < EPSILON && (a.x - c.x).abs() < EPSILON {
        a.y.max(b.y).min(c.y.max(d.y)) - a.y.min(b.y).max(c.y.min(d.y))
    } else if (a.y - b.y).abs() < EPSILON
        && (c.y - d.y).abs() < EPSILON
        && (a.y - c.y).abs() < EPSILON
    {
        a.x.max(b.x).min(c.x.max(d.x)) - a.x.min(b.x).max(c.x.min(d.x))
    } else {
        0.0
    }
}

/// Whether two axis-aligned segments cross: one horizontal and one vertical, each passing strictly inside the other.
fn cross(a: Segment, b: Segment) -> bool {
    let is_horizontal =
        |(p, q): Segment| (p.y - q.y).abs() < EPSILON && (p.x - q.x).abs() > EPSILON;
    let is_vertical = |(p, q): Segment| (p.x - q.x).abs() < EPSILON && (p.y - q.y).abs() > EPSILON;
    let (horizontal, vertical) = if is_horizontal(a) && is_vertical(b) {
        (a, b)
    } else if is_vertical(a) && is_horizontal(b) {
        (b, a)
    } else {
        return false;
    };
    let inside =
        |value: f32, p: f32, q: f32| value > p.min(q) + EPSILON && value < p.max(q) - EPSILON;

    inside(vertical.0.x, horizontal.0.x, horizontal.1.x)
        && inside(horizontal.0.y, vertical.0.y, vertical.1.y)
}

/// The part of `rect` that the axis-aligned `segment` touches, as the range of its axis that is in it, edges
/// included: `None` when it does not touch.
fn touched(segment: Segment, rect: &Rect) -> Option<(f32, f32)> {
    let (a, b) = segment;
    let is_vertical = (a.x - b.x).abs() < EPSILON;
    let (across, low, high, along_low, along_high, across_low, across_high) = if is_vertical {
        (
            a.x,
            a.y.min(b.y),
            a.y.max(b.y),
            rect.top(),
            rect.bottom(),
            rect.left(),
            rect.right(),
        )
    } else {
        (
            a.y,
            a.x.min(b.x),
            a.x.max(b.x),
            rect.left(),
            rect.right(),
            rect.top(),
            rect.bottom(),
        )
    };

    if across < across_low - EPSILON || across > across_high + EPSILON {
        return None;
    }

    let (from, to) = (low.max(along_low), high.min(along_high));

    (from <= to + EPSILON).then_some((from, to))
}

/// Whether `point` is on an edge of `rect`, and not at one of its corners: a port.
fn is_port(point: Point, rect: &Rect) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() < EPSILON;
    let inside_x = point.x > rect.left() + EPSILON && point.x < rect.right() - EPSILON;
    let inside_y = point.y > rect.top() + EPSILON && point.y < rect.bottom() - EPSILON;

    ((near(point.y, rect.top()) || near(point.y, rect.bottom())) && inside_x)
        || ((near(point.x, rect.left()) || near(point.x, rect.right())) && inside_y)
}

/// Every problem of the map of `workflow`, none when it keeps every rule of a map; with `own_lanes`, also the rule that
/// a station off the main row goes beyond the lanes of its own lines.
fn check(workflow: &WorkflowDetail, own_lanes: bool) -> Vec<String> {
    let map = match lay_out(workflow, measure) {
        Ok(map) => map,
        Err(error) => return vec![error.to_string()],
    };
    let mut problems = Vec::new();

    if lay_out(workflow, measure).as_ref() != Ok(&map) {
        problems.push("two layouts of the same workflow differ".to_owned());
    }

    let station = |name: &str| {
        map.stations
            .iter()
            .position(|station| station.state == name)
    };

    // Each state has its station and its stops, and each way out is on one line.
    for state in &workflow.states {
        if station(&state.name).is_none() {
            problems.push(format!("{} has no station", state.name));
        }

        if !map.words.contains(&state.name) {
            problems.push(format!("the words do not say {}", state.name));
        }

        for transition in &state.next {
            let on = map
                .lines
                .iter()
                .filter(|line| line.ids.contains(&transition.id))
                .count();

            if on != 1 {
                problems.push(format!("{} is on {on} lines", transition.id));
            }
        }

        let asked: Vec<&str> = workflow
            .tasks
            .iter()
            .filter(|task| state.task.as_ref() == Some(&task.name))
            .flat_map(|task| task.asks.iter().map(|ask| ask.task.as_str()))
            .collect();
        let stops: Vec<&str> = map
            .stops
            .iter()
            .filter(|stop| stop.state == state.name)
            .map(|stop| stop.task.as_str())
            .collect();

        if stops != asked {
            problems.push(format!(
                "{} has the stops {stops:?}, not {asked:?}",
                state.name
            ));
        }

        if !asked.is_empty() && !map.words.contains(&format!("{} asks", state.name)) {
            problems.push(format!("the words do not say what {} asks", state.name));
        }
    }

    // The boxes: the stations, then the stops. No two overlap, and each is in the map.
    let boxes: Vec<(String, Rect)> = map
        .stations
        .iter()
        .map(|station| (station.state.clone(), station.at))
        .chain(
            map.stops
                .iter()
                .map(|stop| (format!("the stop {} of {}", stop.task, stop.state), stop.at)),
        )
        .collect();

    for (i, (a_name, a)) in boxes.iter().enumerate() {
        if a.left() < 0.0
            || a.top() < 0.0
            || a.right() > map.size.width
            || a.bottom() > map.size.height
        {
            problems.push(format!("{a_name} is out of the map"));
        }

        for (b_name, b) in &boxes[i + 1..] {
            if a.left() < b.right()
                && b.left() < a.right()
                && a.top() < b.bottom()
                && b.top() < a.bottom()
            {
                problems.push(format!("{a_name} and {b_name} overlap"));
            }
        }
    }

    // The paths: the lines, then the ties.
    let mut paths = Vec::new();

    for line in &map.lines {
        let name = format!("the line from {} to {}", line.from, line.to);
        let (Some(from), Some(to)) = (station(&line.from), station(&line.to)) else {
            problems.push(format!("{name} joins no station"));
            continue;
        };

        paths.push(Route {
            name,
            points: line.points.clone(),
            ends: [from, to],
            is_tie: false,
        });
    }

    for (i, stop) in map.stops.iter().enumerate() {
        let name = format!("the tie of the stop {} of {}", stop.task, stop.state);
        let Some(own) = station(&stop.state) else {
            problems.push(format!("{name} ties no station"));
            continue;
        };

        paths.push(Route {
            name,
            points: stop.tie.clone(),
            ends: [map.stations.len() + i, own],
            is_tie: true,
        });
    }

    for path in &paths {
        let name = &path.name;
        let pieces = path.segments();
        let [start_box, end_box] = path.ends.map(|end| boxes[end].1);

        if pieces.is_empty() {
            problems.push(format!("{name} has no segment"));
            continue;
        }

        for point in &path.points {
            if point.x < 0.0
                || point.y < 0.0
                || point.x > map.size.width
                || point.y > map.size.height
            {
                problems.push(format!("{name} goes out of the map"));
            }
        }

        let start = path.points[0];
        let leaves = if path.is_tie {
            (start.x - start_box.right()).abs() < EPSILON
                && start.y > start_box.top() + EPSILON
                && start.y < start_box.bottom() - EPSILON
        } else {
            is_port(start, &start_box)
        };

        if !leaves {
            problems.push(format!("{name} does not leave its face"));
        }

        if !is_port(path.points[path.points.len() - 1], &end_box) {
            problems.push(format!(
                "{name} does not come into a face of {}",
                boxes[path.ends[1]].0
            ));
        }

        // Every segment is horizontal or vertical, long enough for its round corners, and touches no box but its own
        // ends, at their ports.
        for (i, &(a, b)) in pieces.iter().enumerate() {
            let length = (a.x - b.x).abs() + (a.y - b.y).abs();
            let corners = usize::from(i > 0) + usize::from(i + 1 < pieces.len());
            let least = corners as f32 * map.radius;

            if (a.x - b.x).abs() > EPSILON && (a.y - b.y).abs() > EPSILON {
                problems.push(format!("{name} has a slanted segment"));
            }

            if length < least - EPSILON || length < EPSILON {
                problems.push(format!("{name} has a segment of {length}, under {least}"));
            }

            for (other, (other_name, rect)) in boxes.iter().enumerate() {
                let Some((low, high)) = touched((a, b), rect) else {
                    continue;
                };
                let at_start = i == 0 && other == path.ends[0];
                let at_end = i + 1 == pieces.len() && other == path.ends[1];
                let (start, end) = if (a.x - b.x).abs() < EPSILON {
                    (a.y, b.y)
                } else {
                    (a.x, b.x)
                };
                let only =
                    |point: f32| (high - low).abs() < EPSILON && (low - point).abs() < EPSILON;

                if !(at_start && only(start) || at_end && only(end)) {
                    problems.push(format!("{name} crosses {other_name}"));
                }
            }
        }
    }

    // A skip runs above the row of the first state, and a way back below; a line to or from a station off that row,
    // on the side of that station.
    let first_row = station(&workflow.first).map(|first| map.stations[first].at.centre().y);
    let on_row = |rect: &Rect| first_row.is_some_and(|row| (rect.centre().y - row).abs() < EPSILON);
    let row = map.stations.iter().filter(|station| on_row(&station.at));
    let row_top = row
        .clone()
        .map(|station| station.at.top())
        .fold(f32::INFINITY, f32::min);
    let row_bottom = row
        .map(|station| station.at.bottom())
        .fold(f32::NEG_INFINITY, f32::max);

    for (line, path) in map.lines.iter().zip(&paths) {
        let [from, to] = path.ends.map(|end| &map.stations[end]);
        let (from_x, to_x) = (from.at.centre().x, to.at.centre().x);
        let between = map.stations.iter().any(|station| {
            on_row(&station.at) && station.at.centre().x > from_x && station.at.centre().x < to_x
        });
        let off_row = [from, to].into_iter().find(|station| !on_row(&station.at));
        let side = match (off_row, to_x > from_x, between) {
            (Some(off), _, _) if first_row.is_some_and(|row| off.at.centre().y < row) => {
                Side::Above
            }
            (Some(_), _, _) => Side::Below,
            (None, true, false) => Side::Main,
            (None, true, true) => Side::Above,
            (None, false, _) => Side::Below,
        };
        let inner = &line.points[1..line.points.len() - 1];

        if line.side != side {
            problems.push(format!("{} is {:?}, not {side:?}", path.name, line.side));
        }

        if line.side == Side::Above && inner.iter().any(|point| point.y >= row_top) {
            problems.push(format!("{} is not above the main line", path.name));
        }

        if line.side == Side::Below && inner.iter().any(|point| point.y <= row_bottom) {
            problems.push(format!("{} is not below the main line", path.name));
        }
    }

    // The vertical of a line between the main row and a station off it crosses no lane of such a line of another
    // station off the row, on the same side: that station goes beyond its own lane.
    let off_end = |path: &Route| match path.ends.map(|end| on_row(&map.stations[end].at)) {
        [true, false] => Some(path.ends[1]),
        [false, true] => Some(path.ends[0]),
        _ => None,
    };

    for (line, path) in map.lines.iter().zip(&paths) {
        let (true, Some(station)) = (own_lanes, off_end(path)) else {
            continue;
        };
        let segments = path.segments();
        let into = if station == path.ends[0] {
            segments.first()
        } else {
            segments.last()
        };
        let Some(&into) = into else {
            continue;
        };

        for (other_line, other) in map.lines.iter().zip(&paths) {
            let is_other = off_end(other).is_some_and(|end| end != station);

            if other_line.side == line.side
                && is_other
                && other.segments().into_iter().any(|lane| cross(into, lane))
            {
                problems.push(format!(
                    "{} into {} crosses the lane of {}",
                    path.name, map.stations[station].state, other.name
                ));
            }
        }
    }

    // No two paths run along each other. No tie crosses a path, nor two lines between the same two stations.
    for (i, one) in paths.iter().enumerate() {
        for two in &paths[i + 1..] {
            let same_ends = one.ends == two.ends || one.ends == [two.ends[1], two.ends[0]];
            let (one_pieces, two_pieces) = (one.segments(), two.segments());
            let pairs = || {
                one_pieces
                    .iter()
                    .flat_map(|&a| two_pieces.iter().map(move |&b| (a, b)))
            };

            if pairs().any(|(a, b)| shared(a, b) > EPSILON) {
                problems.push(format!(
                    "{} and {} run along each other",
                    one.name, two.name
                ));
            }

            if (one.is_tie || two.is_tie || same_ends) && pairs().any(|(a, b)| cross(a, b)) {
                problems.push(format!("{} and {} cross", one.name, two.name));
            }
        }
    }

    // No segment of a path runs along another of the same path.
    for path in &paths {
        let pieces = path.segments();

        for (i, &a) in pieces.iter().enumerate() {
            if pieces[i + 1..].iter().any(|&b| shared(a, b) > EPSILON) {
                problems.push(format!("{} runs along itself", path.name));
            }
        }
    }

    problems
}

/// Panics with the problems of the map of `workflow`, if any.
fn assert_checked(workflow: &WorkflowDetail, what: &str) {
    let problems = check(workflow, true);

    assert!(problems.is_empty(), "{what}:\n{}", problems.join("\n"));
}

/// The details of the workflows of `workflows/`, by name.
fn workflows() -> Vec<WorkflowDetail> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../workflows");
    let mut details = Vec::new();

    for entry in fs::read_dir(&folder).expect("workflows/ is in the repository") {
        let path = entry.expect("workflows/ can be read").path();
        let file = path.join("workflow.toml");

        // Such as `shared`, which has the texts of several.
        if !file.exists() {
            continue;
        }

        let name = path
            .file_name()
            .expect("a folder has a name")
            .to_string_lossy()
            .into_owned();
        let text = fs::read_to_string(&file).expect("a workflow file can be read");
        let workflow =
            Workflow::parse(&text).unwrap_or_else(|problems| panic!("{name}: {problems:?}"));

        details.push(workflow.detail(&name));
    }

    details.sort_by(|a, b| a.name.cmp(&b.name));
    details
}

#[test]
fn each_workflow_of_the_repository_keeps_the_rules_of_a_map() {
    let details = workflows();

    assert!(!details.is_empty());

    for detail in &details {
        assert_checked(detail, &detail.name);

        if let Some(folder) = std::env::var_os("FLOW_MAP_SVG") {
            let map = lay_out(detail, measure).expect("checked above");
            let file = Path::new(&folder).join(format!("{}.svg", detail.name));

            fs::write(&file, svg(&map)).expect("the folder of FLOW_MAP_SVG can be written");
        }
    }
}

/// A workflow named `name` that starts at `first`, from its states and their ways out, each `(id, to)`.
fn made_up(name: &str, first: &str, states: &[(&str, &[(&str, &str)])]) -> WorkflowDetail {
    WorkflowDetail {
        name: name.to_owned(),
        description: String::new(),
        first: first.to_owned(),
        states: states
            .iter()
            .map(|(state, next)| WorkflowState {
                name: (*state).to_owned(),
                task: None,
                agent: None,
                next: next
                    .iter()
                    .map(|(id, to)| WorkflowTransition {
                        id: (*id).to_owned(),
                        guard: None,
                        to: (*to).to_owned(),
                    })
                    .collect(),
            })
            .collect(),
        tasks: Vec::new(),
        agents: Vec::new(),
        lets: Vec::new(),
    }
}

/// `detail` where each `(state, task, asks)` gives the state its task, which asks the tasks `asks`. Each task asked
/// is a task of the workflow too, which asks none.
fn asking(mut detail: WorkflowDetail, tasks: &[(&str, &str, &[&str])]) -> WorkflowDetail {
    for &(state, task, asks) in tasks {
        if let Some(state) = detail.states.iter_mut().find(|found| found.name == state) {
            state.task = Some(task.to_owned());
        }

        let new = |name: &str, asks: &[&str]| WorkflowTask {
            name: name.to_owned(),
            agent: "agent".to_owned(),
            asks: asks
                .iter()
                .map(|&task| WorkflowAsk {
                    task: task.to_owned(),
                    times: 1,
                })
                .collect(),
            about: None,
        };

        detail.tasks.retain(|found| found.name != task);
        detail.tasks.push(new(task, asks));

        for &asked in asks {
            if !detail.tasks.iter().any(|found| found.name == asked) {
                detail.tasks.push(new(asked, &[]));
            }
        }
    }

    detail
}

#[test]
fn made_up_workflows_keep_the_rules_of_a_map() {
    let cases = [
        asking(
            made_up(
                "stops below",
                "A",
                &[
                    ("A", &[("a1", "B")]),
                    ("B", &[("b1", "C"), ("b2", "X")]),
                    ("C", &[]),
                    ("X", &[("x1", "A")]),
                ],
            ),
            &[
                ("A", "lead", &["code", "architect", "review"]),
                ("B", "check", &["architect", "security", "style"]),
                ("X", "mend", &["code", "test"]),
            ],
        ),
        asking(
            made_up(
                "stops above",
                "A",
                &[
                    ("A", &[("a1", "B"), ("a2", "X"), ("a3", "C")]),
                    ("B", &[("b1", "C"), ("b2", "A"), ("b3", "B")]),
                    ("C", &[]),
                    ("X", &[("x1", "C"), ("x2", "X")]),
                ],
            ),
            &[
                ("A", "lead", &["a", "b"]),
                ("B", "check", &["a long name of a task", "b", "c"]),
                ("X", "mend", &["c", "d"]),
            ],
        ),
        made_up(
            "two ways to one state",
            "A",
            &[
                ("A", &[("a1", "B"), ("a2", "C"), ("a3", "C")]),
                ("B", &[("b1", "C")]),
                ("C", &[]),
            ],
        ),
        made_up(
            "a loop",
            "A",
            &[
                ("A", &[("a1", "A"), ("a2", "B")]),
                ("B", &[("b1", "B"), ("b2", "C")]),
                ("C", &[]),
            ],
        ),
        made_up(
            "nested ways back",
            "A",
            &[
                ("A", &[("a1", "B")]),
                ("B", &[("b1", "C"), ("b2", "A")]),
                ("C", &[("c1", "D"), ("c2", "B"), ("c3", "A")]),
                ("D", &[("d1", "E"), ("d2", "A"), ("d3", "C")]),
                ("E", &[]),
            ],
        ),
        made_up(
            "a way back over several columns, and skips",
            "A",
            &[
                ("A", &[("a1", "B"), ("a2", "D"), ("a3", "E")]),
                ("B", &[("b1", "C")]),
                ("C", &[("c1", "D"), ("c2", "E")]),
                ("D", &[("d1", "E"), ("d2", "A")]),
                ("E", &[]),
            ],
        ),
        // A long station with ways back to each before it, and a state below that goes both ways with it: the
        // faces of the two overlap, and the two lines between them must not cross.
        asking(
            made_up(
                "two ways with a state below a long station",
                "S00x",
                &[
                    ("S00x", &[("s0", "S01xx")]),
                    ("S01xx", &[("s1", "S02xxx")]),
                    ("S02xxx", &[("s2", "S03")]),
                    ("S03", &[("s3", "S04xxxhhhhhhhh")]),
                    (
                        "S04xxxhhhhhhhh",
                        &[
                            ("s4", "S05"),
                            ("r0", "S00x"),
                            ("r1", "S01xx"),
                            ("r2", "S02xxx"),
                            ("r3", "S03"),
                            ("sx", "X"),
                        ],
                    ),
                    ("S05", &[]),
                    ("X", &[("x1", "S04xxxhhhhhhhh")]),
                ],
            ),
            &[
                ("S00x", "one", &[]),
                ("S01xx", "two", &["a"]),
                (
                    "S02xxx",
                    "three",
                    &["a longer task", "e", "ffffffffffffffffffffff", "g"],
                ),
                ("S03", "four", &["ffffffffffffffffffffff"]),
            ],
        ),
        asking(
            made_up(
                "two ways with a state below, beside ways back",
                "S",
                &[
                    ("S", &[("s1", &"M".repeat(26))]),
                    (&"M".repeat(26), &[("m1", "A"), ("m2", "X")]),
                    ("A", &[("a1", "B"), ("a2", &"M".repeat(26))]),
                    ("B", &[("b1", "C"), ("b2", &"M".repeat(26))]),
                    ("C", &[("c1", "E"), ("c2", &"M".repeat(26))]),
                    ("E", &[("e1", "F"), ("e2", &"M".repeat(26))]),
                    ("F", &[]),
                    ("X", &[("x1", &"M".repeat(26))]),
                ],
            ),
            &[
                (&"M".repeat(26), "lead", &["code", "review"]),
                ("X", "mend", &["code", "test"]),
            ],
        ),
        // Two states above that leave one station and come back to the same other: the line to the nearer goes
        // beyond the lane of the line to the farther, which runs under it.
        made_up(
            "two states above between the same stations",
            "S",
            &[
                ("S", &[("s1", "M1")]),
                ("M1", &[("m1", "A"), ("o1", "O1"), ("o2", "O2")]),
                ("A", &[("a1", "B")]),
                ("B", &[("b1", "M2")]),
                ("M2", &[("m2", "E")]),
                ("E", &[]),
                ("O1", &[("p1", "M2")]),
                ("O2", &[("p2", "M2")]),
            ],
        ),
        // X is centred under the long station, before it in the detail, its lanes right of its centre, after its
        // ties, and those of the long station left of its centre, before two ways back from the right.
        asking(
            made_up(
                "ties beside two lines between the same stations",
                "A",
                &[
                    ("A", &[("a1", &"L".repeat(32))]),
                    ("X", &[("x1", &"L".repeat(32))]),
                    (&"L".repeat(32), &[("l1", "E"), ("l2", "X")]),
                    ("E", &[("e1", "F"), ("e2", &"L".repeat(32))]),
                    ("F", &[("f1", "G"), ("f2", &"L".repeat(32))]),
                    ("G", &[]),
                ],
            ),
            &[("X", "mend", &["code", "test", "review"])],
        ),
        made_up(
            "a state centred under a long one",
            "S",
            &[
                ("E", &[]),
                ("M".repeat(30).as_str(), &[("m1", "E"), ("m2", "X")]),
                ("S", &[("s1", &"M".repeat(30))]),
                ("X", &[("x1", &"M".repeat(30))]),
            ],
        ),
        made_up(
            "states off the main line",
            "A",
            &[
                ("A", &[("a1", "B"), ("a2", "X")]),
                ("B", &[("b1", "C"), ("b2", "Y")]),
                ("C", &[]),
                ("X", &[("x1", "Y"), ("x2", "X"), ("x3", "A")]),
                ("Y", &[("y1", "C"), ("y2", "X"), ("y3", "B")]),
                ("Z", &[("z1", "A")]),
            ],
        ),
        made_up("one state", "A", &[("A", &[])]),
        made_up(
            "no end",
            "A",
            &[("A", &[("a1", "B")]), ("B", &[("b1", "A")])],
        ),
    ];

    for case in &cases {
        assert_checked(case, &case.name);
    }
}

#[test]
fn ten_states_in_a_row_make_one_straight_line() {
    let mut detail = made_up("ten", "State 0", &[]);

    detail.states = (0..10)
        .map(|i| WorkflowState {
            name: format!("State {i}"),
            task: None,
            agent: None,
            next: (i < 9)
                .then(|| WorkflowTransition {
                    id: format!("t{i}"),
                    guard: None,
                    to: format!("State {}", i + 1),
                })
                .into_iter()
                .collect(),
        })
        .collect();

    assert_checked(&detail, "ten states");

    let map = lay_out(&detail, measure).expect("the workflow is right");
    let rows: Vec<f32> = map
        .stations
        .iter()
        .map(|station| station.at.centre().y)
        .collect();

    assert!(rows.windows(2).all(|pair| pair[0] == pair[1]));
    assert!(map.lines.iter().all(|line| line.side == Side::Main));
    assert!(
        map.words
            .starts_with("The workflow ten as a line of stations: State 0, State 1,")
    );
}

#[test]
fn the_main_line_is_the_longest_way_to_an_end_in_the_order_of_next() {
    let detail = made_up(
        "order",
        "A",
        &[
            ("A", &[("a1", "C"), ("a2", "B")]),
            ("B", &[("b1", "D")]),
            ("C", &[("c1", "D"), ("c2", "B")]),
            ("D", &[]),
        ],
    );
    let map = lay_out(&detail, measure).expect("the workflow is right");

    assert_eq!(
        map.words,
        "The workflow order as a line of stations: A, C, B, D. Above: A to B, C to D."
    );
}

#[test]
fn a_size_that_cannot_be_laid_out_is_refused() {
    // Such sizes once made a station off the line settle for ever, as it could no longer move by a pixel.
    let huge = |text: &str, kind: Text| {
        let size = measure(text, kind);

        Size {
            width: size.width * 1e7,
            height: size.height,
        }
    };
    let detail = random(2);
    let Err(error) = lay_out(&detail, huge) else {
        panic!("the sizes are refused");
    };

    assert!(error.problems.len() >= detail.states.len());
    assert!(
        error
            .problems
            .iter()
            .all(|problem| matches!(problem, Problem::Size { .. }))
    );

    let wrong = |text: &str, _: Text| Size {
        width: if text == "B" { f32::NAN } else { 40.0 },
        height: if text == "C" { -1.0 } else { 38.0 },
    };
    let detail = made_up("wrong sizes", "A", &[("A", &[]), ("B", &[]), ("C", &[])]);

    assert_eq!(
        lay_out(&detail, wrong).map_err(|error| error.problems),
        Err(vec![
            Problem::Size {
                text: "B".to_owned()
            },
            Problem::Size {
                text: "C".to_owned()
            },
        ])
    );
}

#[test]
fn the_words_say_back_only_for_a_way_back() {
    let detail = made_up(
        "ahead",
        "A",
        &[
            ("A", &[("a1", "B")]),
            ("B", &[("b1", "C")]),
            ("C", &[("c1", "D"), ("c2", "X")]),
            ("D", &[("d1", "E")]),
            ("E", &[]),
            ("X", &[("x1", "A"), ("x2", "E")]),
        ],
    );

    assert_checked(&detail, "ahead");

    let map = lay_out(&detail, measure).expect("the workflow is right");

    assert_eq!(
        map.words,
        "The workflow ahead as a line of stations: A, B, C, D, E. Below: X, from C, back to A, and to E."
    );
}

#[test]
fn a_task_that_names_nothing_is_given() {
    let mut detail = asking(
        made_up("tasks", "A", &[("A", &[("a1", "B")]), ("B", &[])]),
        &[("A", "lead", &["code", "gone"])],
    );

    detail.tasks.retain(|task| task.name != "gone");
    detail.states[1].task = Some("nothing".to_owned());

    assert_eq!(
        lay_out(&detail, measure).map_err(|error| error.problems),
        Err(vec![
            Problem::Asked {
                task: "lead".to_owned(),
                asked: "gone".to_owned()
            },
            Problem::Task {
                state: "B".to_owned(),
                task: "nothing".to_owned()
            },
        ])
    );
}

#[test]
fn every_wrong_name_is_given() {
    let detail = made_up(
        "wrong",
        "Nowhere",
        &[("A", &[("a1", "B"), ("a2", "Gone")]), ("A", &[])],
    );

    assert_eq!(
        lay_out(&detail, measure),
        Err(MapError {
            problems: vec![
                Problem::Twice {
                    state: "A".to_owned()
                },
                Problem::First {
                    first: "Nowhere".to_owned()
                },
                Problem::To {
                    from: "A".to_owned(),
                    id: "a1".to_owned(),
                    to: "B".to_owned()
                },
                Problem::To {
                    from: "A".to_owned(),
                    id: "a2".to_owned(),
                    to: "Gone".to_owned()
                },
            ]
        })
    );
}

#[test]
fn a_dense_workflow_is_laid_out_in_a_bounded_time() {
    // Every state goes to every other, but the last, which ends: the ways from the first are too many to try them
    // all, and the search of the main line stops at its limit of steps.
    let names: Vec<String> = (0..25).map(|i| format!("S{i:02}")).collect();
    let mut detail = made_up("dense", "S00", &[]);

    detail.states = names
        .iter()
        .enumerate()
        .map(|(i, name)| WorkflowState {
            name: name.clone(),
            task: None,
            agent: None,
            next: names
                .iter()
                .enumerate()
                .filter(|&(j, _)| i != j && i + 1 < names.len())
                .map(|(j, to)| WorkflowTransition {
                    id: format!("t{i}_{j}"),
                    guard: None,
                    to: to.clone(),
                })
                .collect(),
        })
        .collect();

    assert_checked(&detail, "dense");
}

/// The states of a made-up workflow, the states that each goes to, and the first, as indices.
type Ways = (Vec<String>, Vec<Vec<usize>>, usize);

/// Up to 12 states, each with up to 3 ways out to any state, their names of several lengths.
fn any_ways(draw: &mut Draw) -> Ways {
    let count = 1 + draw.under(12) as usize;
    let names = (0..count)
        .map(|i| format!("S{i:02}{}", "x".repeat(draw.under(8) as usize)))
        .collect();
    let next = (0..count)
        .map(|_| {
            (0..draw.under(4))
                .map(|_| draw.under(count as u64) as usize)
                .collect()
        })
        .collect();

    (names, next, draw.under(count as u64) as usize)
}

/// A main line of 3 to 8 states, one of them often long, with ways back from it to some before it and to it from some
/// after it, and a state off the line, last, that goes both ways with it: the faces of the two overlap.
fn hub_ways(draw: &mut Draw) -> Ways {
    let count = 3 + draw.under(6) as usize;
    let hub = draw.under(count as u64 - 1) as usize;
    let mut names: Vec<String> = (0..count)
        .map(|i| format!("S{i:02}{}", "x".repeat(draw.under(4) as usize)))
        .collect();
    let mut next: Vec<Vec<usize>> = (0..count)
        .map(|i| {
            if i + 1 < count {
                vec![i + 1]
            } else {
                Vec::new()
            }
        })
        .collect();

    names[hub].push_str(&"h".repeat(draw.under(30) as usize));

    for other in 0..count {
        if other != hub && draw.under(3) > 0 {
            if other < hub {
                next[hub].push(other);
            } else {
                next[other].push(hub);
            }
        }
    }

    names.push(format!("X{}", "x".repeat(draw.under(8) as usize)));
    next[hub].push(count);
    next.push(vec![hub]);

    (names, next, 0)
}

/// A made-up workflow: one in four as `hub_ways` makes them, the others as `any_ways`; two states in three have a
/// task, which asks up to 5 of a few tasks, some asked by several.
fn random(seed: u64) -> WorkflowDetail {
    let mut draw = Draw::new(seed);
    let (names, next, first) = if seed % 4 == 3 {
        hub_ways(&mut draw)
    } else {
        any_ways(&mut draw)
    };
    let mut id = 0;
    let states = names
        .iter()
        .zip(&next)
        .map(|(name, next)| WorkflowState {
            name: name.clone(),
            task: None,
            agent: None,
            next: next
                .iter()
                .map(|&to| {
                    id += 1;

                    WorkflowTransition {
                        id: format!("t{id}"),
                        guard: None,
                        to: names[to].clone(),
                    }
                })
                .collect(),
        })
        .collect();
    let detail = WorkflowDetail {
        name: format!("random {seed}"),
        description: String::new(),
        first: names[first].clone(),
        states,
        tasks: Vec::new(),
        agents: Vec::new(),
        lets: Vec::new(),
    };
    let pool = [
        "a",
        "bb",
        "a task",
        "dddd",
        "a longer task",
        "e",
        "ffffffffffffffffffffff",
        "g",
    ];
    let mut tasks: Vec<(String, String, Vec<&str>)> = Vec::new();

    for name in &names {
        if draw.under(3) == 0 {
            continue;
        }

        let from = draw.under(pool.len() as u64) as usize;
        let asks = (0..draw.under(6) as usize)
            .map(|i| pool[(from + i) % pool.len()])
            .collect();

        tasks.push((name.clone(), format!("task of {name}"), asks));
    }

    let tasks: Vec<(&str, &str, &[&str])> = tasks
        .iter()
        .map(|(state, task, asks)| (state.as_str(), task.as_str(), asks.as_slice()))
        .collect();

    asking(detail, &tasks)
}

#[test]
fn random_workflows_keep_the_rules_of_a_map() {
    let seeds = match std::env::var("FLOW_SEED") {
        Ok(seed) => {
            let seed = seed.parse().expect("FLOW_SEED is a number");

            seed..=seed
        }
        Err(_) => 0..=19999,
    };

    // Not the rule of own lanes, which some cannot keep while each station off the row goes beyond every lane over it:
    // two lines whose lanes each run over the station off the row of the other, as when their states interleave along
    // the row, or when the port of one lands on its station of the row under the station of the other.
    for seed in seeds {
        let detail = random(seed);
        let problems = check(&detail, false);

        assert!(
            problems.is_empty(),
            "seed {seed}, run again with FLOW_SEED={seed}:\n{}\n{detail:#?}",
            problems.join("\n")
        );
    }
}

/// The map drawn as an SVG, plainly: boxes, lines with round corners, names, and the stops with their ties, dotted.
fn svg(map: &Map) -> String {
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" \
         font-family=\"sans-serif\" font-size=\"14\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#17181b\"/>\n",
        w = map.size.width,
        h = map.size.height
    );

    for line in &map.lines {
        let colour = match line.side {
            Side::Main => "#8a8d96",
            Side::Above => "#6b8fb3",
            Side::Below => "#a0706a",
        };

        out.push_str(&format!(
            "<path d=\"{}\" stroke=\"{colour}\" stroke-width=\"6\" fill=\"none\" stroke-linecap=\"round\"><title>{}</title></path>\n",
            path(&line.points, map.radius),
            line.ids.join(", ")
        ));
    }

    for station in &map.stations {
        let rect = &station.at;
        let centre = rect.centre();

        out.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"#f4f2ee\"/>\n\
             <text x=\"{}\" y=\"{}\" text-anchor=\"middle\" dominant-baseline=\"central\" fill=\"#17181b\" \
             font-weight=\"700\">{}</text>\n",
            rect.left(),
            rect.top(),
            rect.size.width,
            rect.size.height,
            rect.size.height / 2.0,
            centre.x,
            centre.y,
            station.state
        ));
    }

    for stop in &map.stops {
        let rect = &stop.at;
        let centre = rect.centre();

        out.push_str(&format!(
            "<path d=\"{}\" stroke=\"#5b5e68\" stroke-width=\"3\" stroke-dasharray=\"2 9\" fill=\"none\" \
             stroke-linecap=\"round\"/>\n\
             <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"8\" fill=\"#26272c\" stroke=\"#5b5e68\" \
             stroke-width=\"1.5\"/>\n\
             <text x=\"{}\" y=\"{}\" text-anchor=\"middle\" dominant-baseline=\"central\" fill=\"#f4f2ee\" \
             font-weight=\"700\">{}</text>\n",
            path(&stop.tie, map.radius),
            rect.left(),
            rect.top(),
            rect.size.width,
            rect.size.height,
            centre.x,
            centre.y,
            stop.task
        ));
    }

    out.push_str(&format!("<desc>{}</desc>\n</svg>\n", map.words));
    out
}

/// The SVG path of `points`, each corner rounded with `radius`.
fn path(points: &[Point], radius: f32) -> String {
    let mut d = format!("M{} {}", points[0].x, points[0].y);

    for i in 1..points.len() {
        let point = points[i];

        if i + 1 == points.len() {
            d.push_str(&format!(" L{} {}", point.x, point.y));
            break;
        }

        let (before, after) = (points[i - 1], points[i + 1]);
        let toward = |from: Point, to: Point| {
            let length = (to.x - from.x).abs() + (to.y - from.y).abs();

            Point {
                x: from.x + (to.x - from.x) / length * radius,
                y: from.y + (to.y - from.y) / length * radius,
            }
        };
        let (start, end) = (toward(point, before), toward(point, after));

        d.push_str(&format!(
            " L{} {} Q{} {} {} {}",
            start.x, start.y, point.x, point.y, end.x, end.y
        ));
    }

    d
}
