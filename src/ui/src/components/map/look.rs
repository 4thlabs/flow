//! How a map looks: the one place that says the font and the padding of its texts, which make the size of their boxes,
//! and the colours and the corners of its parts. flow-map lays it out from those sizes, which are not those of the
//! pages.

use flow_api::Status;
use flow_map::{Size, Text};
use nsh_base::ButtonElement;
use nsh_core::prelude::*;

use crate::runs::tone;
use crate::theme::colour;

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
    // 32 points high in Inter, whose line is 1.21 of its size.
    pad_y: 6.32,
};

/// The name of a task asked, in its stop.
const STOP: Look = Look {
    size: 14.0,
    weight: FontWeight::BOLD,
    pad_x: 14.0,
    // 30 points high in Inter.
    pad_y: 6.53,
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

/// The name of a state or of a task, `name`, in the look of `kind`: no setting of the user makes it larger than its box.
pub(super) fn named(name: &str, kind: Text) -> nsh_core::element::Text {
    let look = look(kind);

    text(name.to_owned())
        .text_size(px(look.size))
        .font_weight(look.weight)
        .allow_font_scaling(false)
}

/// `station`, round, in `ground`, on the colour that `tone` gives. The ring of the keyboard is around it, apart from it:
/// its ground may be of the same colour, and its box is the one that the map laid out.
pub(super) fn station(
    station: ButtonElement,
    tone: impl Fn() -> AdaptiveColor + 'static,
) -> ButtonElement {
    let working = colour(|theme| theme.working);

    station
        .rounded_full()
        .bg(tone)
        .text_color(colour(|theme| theme.ground))
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(working)
        })
}

/// `stop`, in `quiet`, on `panel`, in an edge, and filled with `working` while it is `lit`.
pub(super) fn stop<S: Styled>(stop: S, lit: impl Fn() -> bool + Copy + 'static) -> S {
    let working = colour(|theme| theme.working);
    let inked =
        move |ink: AdaptiveColor, plain: AdaptiveColor| move || if lit() { ink } else { plain };

    stop.rounded(px(8.0))
        .bg(inked(working, colour(|theme| theme.panel)))
        .inset_ring(px(1.5))
        .inset_ring_color(inked(working, colour(|theme| theme.edge)))
        .text_color(inked(
            colour(|theme| theme.ground),
            colour(|theme| theme.quiet),
        ))
}

/// `train`, the halo around the station of a run that does `status`, in its tone.
pub(super) fn train<S: Styled>(train: S, status: impl Fn() -> Option<Status> + 'static) -> S {
    train.rounded_full().bg(move || {
        status().map_or(AdaptiveColor::default(), |status| {
            colour(tone(&status)).opacity(0.32)
        })
    })
}

/// `ring`, which grows out of the train while the run works, in `working`.
pub(super) fn ring<S: Styled>(ring: S) -> S {
    ring.rounded_full()
        .bg(colour(|theme| theme.working).opacity(0.5))
}
