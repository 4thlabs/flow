//! The states off the main line: on which side of it each goes, in which order they are placed, and where along the
//! line each one settles.

use std::collections::VecDeque;

use crate::layout::{COLUMN_GAP, MARGIN, PORT_GAP, Pair, Side};

/// Where a state goes on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// On the main line, in this column, from 0.
    Column(usize),
    /// Off it, on this side, between its neighbours.
    Off(Side),
    /// With no way to or from the main line, even through other states: at the end of the side below.
    Apart,
}

impl Place {
    /// The side of the main line where its station is, `Side::Main` on it.
    pub(crate) fn side(self) -> Side {
        match self {
            Self::Column(_) => Side::Main,
            Self::Off(side) => side,
            Self::Apart => Side::Below,
        }
    }
}

/// The place of each of the `count` states, the columns that each group off the main line is entered from, and the
/// states off the main line in the order they are placed: from the main
/// line outward, whatever the direction of the ways, so that a state is placed after the neighbours that link it to
/// the line; then those apart, in the order of the detail.
///
/// The states off the line joined by ways between them are a group, which takes one side, so that no line goes from
/// one side of the main line to the other. A group goes below when a way leads from it back to a column at or left of
/// a column that it is entered from, as a way back does; above otherwise.
pub(crate) fn places(pairs: &[Pair], main: &[usize], count: usize) -> Places {
    let mut place = vec![Place::Apart; count];

    for (column, &state) in main.iter().enumerate() {
        place[state] = Place::Column(column);
    }

    let (group, groups) = groups(pairs, &place);
    let mut entered = vec![Vec::new(); groups];
    let mut left_to = vec![Vec::new(); groups];

    for pair in pairs {
        if let (Place::Column(column), Some(to)) = (place[pair.from], group[pair.to]) {
            entered[to].push(column);
        }

        if let (Some(from), Place::Column(column)) = (group[pair.from], place[pair.to]) {
            left_to[from].push(column);
        }
    }

    for state in 0..count {
        let Some(own) = group[state] else {
            continue;
        };

        if entered[own].is_empty() && left_to[own].is_empty() {
            continue;
        }

        let below = left_to[own].iter().any(|&to| goes_back(to, &entered[own]));

        place[state] = Place::Off(if below { Side::Below } else { Side::Above });
    }

    let mut seen: Vec<bool> = place
        .iter()
        .map(|place| matches!(place, Place::Column(_)))
        .collect();
    let mut queue: VecDeque<usize> = main.iter().copied().collect();
    let mut order = Vec::new();

    while let Some(state) = queue.pop_front() {
        for other in neighbours(pairs, state) {
            if !seen[other] {
                seen[other] = true;
                order.push(other);
                queue.push_back(other);
            }
        }
    }

    order.extend((0..count).filter(|&state| !seen[state]));

    let entered = group
        .iter()
        .map(|own| own.map_or_else(Vec::new, |own| entered[own].clone()))
        .collect();

    Places {
        place,
        order,
        entered,
    }
}

/// Where the states go, as `places` decides it.
#[derive(Debug)]
pub(crate) struct Places {
    /// The place of each state.
    pub(crate) place: Vec<Place>,
    /// The states off the main line, in the order they are placed.
    pub(crate) order: Vec<usize>,
    /// For each state off the main line, the columns that its group is entered from; none for the others.
    pub(crate) entered: Vec<Vec<usize>>,
}

/// Whether a way to the column `to` goes back, from a state whose group is `entered` from those columns: it goes to
/// a column at or left of one of them.
pub(crate) fn goes_back(to: usize, entered: &[usize]) -> bool {
    entered.iter().any(|&from| to <= from)
}

/// The group of each state off the main line, `None` for those on it, and the number of groups.
fn groups(pairs: &[Pair], place: &[Place]) -> (Vec<Option<usize>>, usize) {
    let mut group = vec![None; place.len()];
    let mut groups = 0;

    for start in 0..place.len() {
        if place[start] != Place::Apart || group[start].is_some() {
            continue;
        }

        let mut queue = VecDeque::from([start]);

        group[start] = Some(groups);

        while let Some(state) = queue.pop_front() {
            for other in neighbours(pairs, state) {
                if place[other] == Place::Apart && group[other].is_none() {
                    group[other] = Some(groups);
                    queue.push_back(other);
                }
            }
        }

        groups += 1;
    }

    (group, groups)
}

/// The states that a way joins to `state`, either way, in the order of `pairs`.
pub(crate) fn neighbours(pairs: &[Pair], state: usize) -> impl Iterator<Item = usize> {
    pairs.iter().filter_map(move |pair| {
        if pair.from == state {
            Some(pair.to)
        } else if pair.to == state {
            Some(pair.from)
        } else {
            None
        }
    })
}

/// The left edge of the block of a station off the main line, the station and its stops, `width` wide, with the
/// ports of its lanes at `ports` from its left edge on the face toward the main line, that would go at `wanted`: pushed
/// right past each station of its side in `taken`, as left and right edges, so that a line into one
/// never crosses another; and past each port of the main line in `avoid`, on the faces of its side, so that no two
/// verticals run along each other and each line has room for its corners.
///
/// Each step goes right past a station, or past a port of the main line for good: so there are at most as many steps
/// as obstacles, whatever the sizes.
pub(crate) fn settle(
    wanted: f32,
    width: f32,
    ports: &[f32],
    taken: &[(f32, f32)],
    avoid: &[f32],
) -> f32 {
    let mut left = wanted.max(MARGIN);

    for _ in 0..=taken.len() + ports.len() * avoid.len() {
        let past_box = taken
            .iter()
            .filter(|&&(other_left, other_right)| {
                left < other_right + COLUMN_GAP && other_left < left + width + COLUMN_GAP
            })
            .map(|&(_, other_right)| other_right + COLUMN_GAP)
            .max_by(f32::total_cmp);

        if let Some(past_box) = past_box {
            left = past_box;
            continue;
        }

        // One more pixel, so that rounding cannot leave a port a hair too near and loop again.
        let past_port = ports
            .iter()
            .map(|port| left + port)
            .flat_map(|port| {
                avoid
                    .iter()
                    .filter(move |&&main| (port - main).abs() < PORT_GAP)
                    .map(move |&main| main + PORT_GAP + 1.0 - port)
            })
            .max_by(f32::total_cmp);

        match past_port {
            Some(shift) => left += shift,
            None => break,
        }
    }

    left
}
