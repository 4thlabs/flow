//! The map of each workflow of `workflows/`, and of made-up ones, some at random: each is checked by `check`, the same
//! way.
//!
//! With `FLOW_MAP_SVG=<folder>`, the map of each workflow of `workflows/` is written there as an SVG, to look at.
//! `FLOW_SEED=<seed>` lays out the made-up workflow of one seed only.

use std::{fs, path::Path};

use flow_api::{WorkflowDetail, WorkflowState, WorkflowTransition};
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

/// The segments of each line, in order.
fn segments(map: &Map) -> Vec<Vec<Segment>> {
    map.lines
        .iter()
        .map(|line| {
            line.points
                .windows(2)
                .map(|pair| (pair[0], pair[1]))
                .collect()
        })
        .collect()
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

/// Every problem of the map of `workflow`, none when it keeps every rule of a map.
fn check(workflow: &WorkflowDetail) -> Vec<String> {
    let map = match lay_out(workflow, measure) {
        Ok(map) => map,
        Err(error) => return vec![error.to_string()],
    };
    let mut problems = Vec::new();

    if lay_out(workflow, measure).as_ref() != Ok(&map) {
        problems.push("two layouts of the same workflow differ".to_owned());
    }

    let station = |name: &str| map.stations.iter().find(|station| station.state == name);

    // Each state has its station, and each way out is on one line.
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
    }

    // No two stations overlap, and each is in the map.
    for (i, a) in map.stations.iter().enumerate() {
        let (a_rect, size) = (&a.at, map.size);

        if a_rect.left() < 0.0
            || a_rect.top() < 0.0
            || a_rect.right() > size.width
            || a_rect.bottom() > size.height
        {
            problems.push(format!("{} is out of the map", a.state));
        }

        for b in &map.stations[i + 1..] {
            let b_rect = &b.at;

            if a_rect.left() < b_rect.right()
                && b_rect.left() < a_rect.right()
                && a_rect.top() < b_rect.bottom()
                && b_rect.top() < a_rect.bottom()
            {
                problems.push(format!("{} and {} overlap", a.state, b.state));
            }
        }
    }

    let segments = segments(&map);
    let first_row = station(&workflow.first).map(|first| first.at.centre().y);

    for (line, pieces) in map.lines.iter().zip(&segments) {
        let name = format!("the line from {} to {}", line.from, line.to);
        let (Some(from), Some(to)) = (station(&line.from), station(&line.to)) else {
            problems.push(format!("{name} joins no station"));
            continue;
        };

        if pieces.is_empty() {
            problems.push(format!("{name} has no segment"));
        }

        for point in &line.points {
            if point.x < 0.0
                || point.y < 0.0
                || point.x > map.size.width
                || point.y > map.size.height
            {
                problems.push(format!("{name} goes out of the map"));
            }
        }

        if !line
            .points
            .first()
            .is_some_and(|&point| is_port(point, &from.at))
        {
            problems.push(format!("{name} does not leave a face of {}", line.from));
        }

        if !line
            .points
            .last()
            .is_some_and(|&point| is_port(point, &to.at))
        {
            problems.push(format!("{name} does not come into a face of {}", line.to));
        }

        // Every segment is horizontal or vertical, long enough for its round corners, and touches no station but its
        // own ends, at their ports.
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

            for other in &map.stations {
                let Some((low, high)) = touched((a, b), &other.at) else {
                    continue;
                };
                let at_start = i == 0 && other.state == line.from;
                let at_end = i + 1 == pieces.len() && other.state == line.to;
                let (start, end) = if (a.x - b.x).abs() < EPSILON {
                    (a.y, b.y)
                } else {
                    (a.x, b.x)
                };
                let only =
                    |point: f32| (high - low).abs() < EPSILON && (low - point).abs() < EPSILON;

                if !(at_start && only(start) || at_end && only(end)) {
                    problems.push(format!("{name} crosses {}", other.state));
                }
            }
        }

        // A skip runs above the row of the first state, and a way back below; a line to or from a station off that
        // row, on the side of that station.
        let on_row =
            |rect: &Rect| first_row.is_some_and(|row| (rect.centre().y - row).abs() < EPSILON);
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

        if line.side != side {
            problems.push(format!("{name} is {:?}, not {side:?}", line.side));
        }

        let row = map.stations.iter().filter(|station| on_row(&station.at));
        let row_top = row
            .clone()
            .map(|station| station.at.top())
            .fold(f32::INFINITY, f32::min);
        let row_bottom = row
            .map(|station| station.at.bottom())
            .fold(f32::NEG_INFINITY, f32::max);
        let inner = &line.points[1..line.points.len() - 1];

        if line.side == Side::Above && inner.iter().any(|point| point.y >= row_top) {
            problems.push(format!("{name} is not above the main line"));
        }

        if line.side == Side::Below && inner.iter().any(|point| point.y <= row_bottom) {
            problems.push(format!("{name} is not below the main line"));
        }
    }

    // Two lines between the same two stations never cross.
    for (i, one) in map.lines.iter().enumerate() {
        for (j, two) in map.lines.iter().enumerate().skip(i + 1) {
            let same_ends = (one.from == two.from && one.to == two.to)
                || (one.from == two.to && one.to == two.from);
            let crossing = segments[i]
                .iter()
                .any(|&a| segments[j].iter().any(|&b| cross(a, b)));

            if same_ends && crossing {
                problems.push(format!(
                    "the two lines between {} and {} cross",
                    one.from, one.to
                ));
            }
        }
    }

    // No two lines share a collinear piece.
    let all: Vec<(usize, usize, Segment)> = segments
        .iter()
        .enumerate()
        .flat_map(|(line, pieces)| {
            pieces
                .iter()
                .enumerate()
                .map(move |(i, &piece)| (line, i, piece))
        })
        .collect();

    for (k, &(line, i, (a, b))) in all.iter().enumerate() {
        for &(other_line, j, (c, d)) in &all[k + 1..] {
            let shared = if (a.x - b.x).abs() < EPSILON
                && (c.x - d.x).abs() < EPSILON
                && (a.x - c.x).abs() < EPSILON
            {
                a.y.max(b.y).min(c.y.max(d.y)) - a.y.min(b.y).max(c.y.min(d.y))
            } else if (a.y - b.y).abs() < EPSILON
                && (c.y - d.y).abs() < EPSILON
                && (a.y - c.y).abs() < EPSILON
            {
                a.x.max(b.x).min(c.x.max(d.x)) - a.x.min(b.x).max(c.x.min(d.x))
            } else {
                0.0
            };

            if shared > EPSILON {
                let (one, two) = (&map.lines[line], &map.lines[other_line]);

                problems.push(format!(
                    "segment {i} of {} to {} and segment {j} of {} to {} share a piece",
                    one.from, one.to, two.from, two.to
                ));
            }
        }
    }

    problems
}

/// Panics with the problems of the map of `workflow`, if any.
fn assert_checked(workflow: &WorkflowDetail, what: &str) {
    let problems = check(workflow);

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

#[test]
fn made_up_workflows_keep_the_rules_of_a_map() {
    let cases = [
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
    // Seed 2 once looped for ever with these sizes, as a station far right could no longer move by a pixel.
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

    assert_eq!(error.problems.len(), detail.states.len());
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

/// A made-up workflow of up to 12 states, each with up to 3 ways out to any state, its names of several lengths.
fn random(seed: u64) -> WorkflowDetail {
    let mut draw = Draw::new(seed);
    let count = 1 + draw.under(12) as usize;
    let names: Vec<String> = (0..count)
        .map(|i| format!("S{i:02}{}", "x".repeat(draw.under(8) as usize)))
        .collect();
    let mut id = 0;
    let states = names
        .iter()
        .map(|name| WorkflowState {
            name: name.clone(),
            task: None,
            agent: None,
            next: (0..draw.under(4))
                .map(|_| {
                    id += 1;

                    WorkflowTransition {
                        id: format!("t{id}"),
                        guard: None,
                        to: names[draw.under(count as u64) as usize].clone(),
                    }
                })
                .collect(),
        })
        .collect();

    WorkflowDetail {
        name: format!("random {seed}"),
        description: String::new(),
        first: names[draw.under(count as u64) as usize].clone(),
        states,
        tasks: Vec::new(),
        agents: Vec::new(),
        lets: Vec::new(),
    }
}

#[test]
fn random_workflows_keep_the_rules_of_a_map() {
    let seeds = match std::env::var("FLOW_SEED") {
        Ok(seed) => {
            let seed = seed.parse().expect("FLOW_SEED is a number");

            seed..=seed
        }
        Err(_) => 0..=1999,
    };

    for seed in seeds {
        let detail = random(seed);
        let problems = check(&detail);

        assert!(
            problems.is_empty(),
            "seed {seed}, run again with FLOW_SEED={seed}:\n{}\n{detail:#?}",
            problems.join("\n")
        );
    }
}

/// The map drawn as an SVG, plainly: boxes, lines with round corners, and names.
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
