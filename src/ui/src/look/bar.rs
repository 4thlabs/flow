//! The first line of a column, nsh-base's `title_bar`: with those of the other columns, it is the title bar of the
//! window, which hides the one of the system.

use nsh_base::{TitleBarElement, title_bar};
use nsh_core::prelude::*;

use super::sizes::sizes;
use super::space::PARTS;

/// The space above the lines of a bar, and below them.
const BAR: f32 = 10.0;

/// The space that the parts of a page leave under a bar, which holds the rest of it.
pub(crate) const BELOW_BAR: f32 = PARTS - BAR;

/// The bar of a column, on top of it and out of what scrolls, where `lines` start `pad` points in, past the buttons of
/// the window where it meets them. A press on it moves the window, and its controls take theirs.
pub(crate) fn bar(pad: f32, lines: View) -> TitleBarElement {
    title_bar()
        .px(px(pad))
        .py(px(BAR))
        .child(lines.flex_1().min_w(px(0.0)))
}

/// A line of a [`bar`], with `shown` in its middle: as high as a field, so that the first ones of the columns are on
/// one axis, whatever they hold.
pub(crate) fn bar_line(shown: impl IntoElement) -> View {
    view()
        .min_h(px(sizes().field.height))
        .justify_center()
        .child(shown)
}

/// The height of a [`bar`] of one line, in whose middle the system puts the buttons of the window.
pub(crate) fn bar_height() -> f32 {
    sizes().field.height + 2.0 * BAR
}
