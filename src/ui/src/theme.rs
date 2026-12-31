//! The colours of the UI, each taken from the theme by its name.

use flow_api::{Colour, Theme};
use nsh_core::prelude::*;

/// The colour of the theme that `pick` names, as nsh draws it: `colour(|theme| theme.panel)`. No view writes a colour
/// of its own.
///
/// # Panics
///
/// When no theme is provided above the view: the root provides it.
pub(crate) fn colour(pick: fn(&Theme) -> Colour) -> AdaptiveColor {
    let theme = use_context::<Theme>().expect("the root provides the theme");
    let [red, green, blue] = pick(&theme).rgb();

    rgb(u32::from_be_bytes([0, red, green, blue])).into()
}
