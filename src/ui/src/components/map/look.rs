//! How the texts of a map look, and the size of their boxes: the one place that says their font and their padding.

use flow_map::{Size, Text};
use nsh_core::prelude::*;

/// The type of a text of the map, and the room around it in its box.
#[derive(Debug)]
pub(super) struct Look {
    /// The size of its font.
    pub(super) size: f32,
    /// The weight of its font.
    pub(super) weight: FontWeight,
    /// The room on its left and on its right.
    pad_x: f32,
    /// The room above it and below it.
    pad_y: f32,
}

/// The name of a state, in its station.
const STATION: Look = Look {
    size: 16.0,
    weight: FontWeight::EXTRA_BOLD,
    pad_x: 18.0,
    // 32 points high in Overpass, whose line is 1.266 of its size.
    pad_y: 5.9,
};

/// The name of a task asked, in its stop.
const STOP: Look = Look {
    size: 14.0,
    weight: FontWeight::BOLD,
    pad_x: 14.0,
    // 30 points high in Overpass.
    pad_y: 6.15,
};

/// How `text` looks.
pub(super) fn look(text: Text) -> &'static Look {
    match text {
        Text::Station => &STATION,
        Text::Stop => &STOP,
    }
}

impl Look {
    /// The box of `text` in the font `family`, as the platform measures it, with its padding: the box that the map
    /// lays out, and the view draws.
    pub(super) fn measure(&self, family: &str, text: &str) -> Size {
        let metrics = text_metrics(&format!("{} {}px {family}", self.weight.0, self.size), text);

        Size {
            width: metrics.width.0 + 2.0 * self.pad_x,
            height: metrics.height.0 + 2.0 * self.pad_y,
        }
    }
}
