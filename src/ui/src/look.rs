//! The look of nsh-base's components in flow, each written once from the theme: nsh gives them none. A part takes its
//! buttons from here, and only lays them out.

use nsh_base::{ButtonElement, button};
use nsh_core::prelude::*;

use crate::theme::colour;

/// The height of what takes a press, which a finger reaches.
const PRESS: f32 = 44.0;

/// The button that goes to another column of a compact window: `label`, in `working`, on no ground of its own, at the
/// start of its line.
pub(crate) fn way(label: &'static str) -> ButtonElement {
    button()
        .self_start()
        .min_h(px(PRESS))
        .justify_center()
        .active(|style| style.opacity(0.85))
        .child(
            text(label)
                .font_weight(FontWeight::BOLD)
                .text_color(colour(|theme| theme.working)),
        )
}
