//! The words that say a map, for a screen reader: what the drawing shows, from the same decisions.

use crate::layout::{Line, Side};

/// The map said in words: the main line in order, the stations off it, then the lines above it and below it, in the
/// order of the map. `main` and `off` are names of states, as `lines` are.
pub(crate) fn words(workflow: &str, main: &[&str], off: &[&str], lines: &[Line]) -> String {
    let mut text = format!(
        "The workflow {workflow} as a line of stations: {}.",
        main.join(", ")
    );

    if !off.is_empty() {
        text.push_str(&format!(" Off the line: {}.", off.join(", ")));
    }

    let on_main = |state: &str| main.contains(&state);
    let said = |side: Side| {
        lines
            .iter()
            .filter(|line| line.side == side)
            .map(|line| {
                let way = if side == Side::Below && on_main(&line.from) && on_main(&line.to) {
                    "back to"
                } else {
                    "to"
                };

                format!("{} {way} {}", line.from, line.to)
            })
            .collect::<Vec<_>>()
    };

    for (side, title) in [(Side::Above, "Above"), (Side::Below, "Below")] {
        let ways = said(side);

        if !ways.is_empty() {
            text.push_str(&format!(" {title}: {}.", ways.join(", ")));
        }
    }

    text
}
