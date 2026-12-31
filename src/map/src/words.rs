//! The words that say a map, for a screen reader: what the drawing shows, from the same decisions.

use flow_api::WorkflowDetail;

use crate::{
    layout::{Pair, Side},
    off_line::{Place, goes_back},
    stops::Stops,
};

/// The map of `workflow` said in words: the main line in order; above it, then below it, its lines, then each state
/// off it with the states that its ways come from, and those they go back to or on to, after the columns that its
/// group is `entered` from; then the states apart; then each station that asks, with its `stops` in the order of its
/// asks. Each list goes from left to right, as the drawing does, after the `centres` of the stations.
pub(crate) fn words(
    workflow: &WorkflowDetail,
    place: &[Place],
    entered: &[Vec<usize>],
    centres: &[f32],
    pairs: &[Pair],
    sides: &[Side],
    stops: &[Stops],
) -> String {
    let name = |state: usize| workflow.states[state].name.as_str();
    let by_x = |mut states: Vec<usize>| {
        states.sort_by(|&a, &b| centres[a].total_cmp(&centres[b]));
        states
    };
    // A way out of a state off the line goes back to a column at or left of one that its group is entered from, as
    // the rule that sends it below says; to any other state, it goes on.
    let off_item = |state: usize| {
        let from = by_x(
            pairs
                .iter()
                .filter(|pair| pair.to == state)
                .map(|pair| pair.from)
                .collect(),
        );
        let (back, on): (Vec<usize>, Vec<usize>) = pairs
            .iter()
            .filter(|pair| pair.from == state)
            .map(|pair| pair.to)
            .partition(|&to| matches!(place[to], Place::Column(column) if goes_back(column, &entered[state])));
        let mut item = name(state).to_owned();

        if !from.is_empty() {
            item.push_str(", from ");
            item.push_str(&listed(from.into_iter().map(name)));
        }

        let goes_on = if back.is_empty() {
            ", to "
        } else {
            ", and to "
        };

        if !back.is_empty() {
            item.push_str(", back to ");
            item.push_str(&listed(by_x(back).into_iter().map(name)));
        }

        if !on.is_empty() {
            item.push_str(goes_on);
            item.push_str(&listed(by_x(on).into_iter().map(name)));
        }

        item
    };
    let is_main = |state: usize| matches!(place[state], Place::Column(_));

    let main = by_x((0..place.len()).filter(|&state| is_main(state)).collect());
    let mut text = format!(
        "The workflow {} as a line of stations: {}.",
        workflow.name,
        main.into_iter().map(name).collect::<Vec<_>>().join(", ")
    );

    for (side, title, way) in [
        (Side::Above, "Above", "to"),
        (Side::Below, "Below", "back to"),
    ] {
        let mut lines: Vec<&Pair> = pairs
            .iter()
            .zip(sides)
            .filter(|&(pair, &line_side)| {
                line_side == side && is_main(pair.from) && is_main(pair.to)
            })
            .map(|(pair, _)| pair)
            .collect();

        lines.sort_by(|a, b| {
            centres[a.from]
                .total_cmp(&centres[b.from])
                .then(centres[a.to].total_cmp(&centres[b.to]))
        });

        let mut items: Vec<String> = lines
            .into_iter()
            .map(|pair| format!("{} {way} {}", name(pair.from), name(pair.to)))
            .collect();
        let off = by_x(
            (0..place.len())
                .filter(|&state| place[state] == Place::Off(side))
                .collect(),
        );

        for state in off {
            let and = if items.is_empty() { "" } else { "and " };

            items.push(format!("{and}{}", off_item(state)));
        }

        if !items.is_empty() {
            text.push_str(&format!(" {title}: {}.", items.join(", ")));
        }
    }

    let apart = by_x(
        (0..place.len())
            .filter(|&state| place[state] == Place::Apart)
            .collect(),
    );

    if !apart.is_empty() {
        let items: Vec<String> = apart.into_iter().map(off_item).collect();

        text.push_str(&format!(" Apart from the line: {}.", items.join("; ")));
    }

    for state in by_x((0..place.len()).collect()) {
        let tasks = &stops[state].tasks;

        if !tasks.is_empty() {
            text.push_str(&format!(
                " {} asks {}.",
                name(state),
                listed(tasks.iter().map(String::as_str))
            ));
        }
    }

    text
}

/// `names` as a list read aloud: `A`, `A and B`, `A, B and C`.
fn listed<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.collect();

    match names.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}
