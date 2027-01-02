//! The spaces that several pages share, in points. The others are of the page that lays out its parts.

use super::sizes::{EDGE, sizes};

/// The space at the left, at the right and below what a page shows. A part as wide as its column takes it back.
pub(crate) const MARGIN: f32 = 28.0;

/// The space above what a column shows, and around what floats over the window.
pub(crate) const TOP: f32 = 20.0;

/// The space at the left and at the right of what a narrow column shows, such as the side bar.
pub(crate) const SIDE: f32 = 12.0;

/// The space between the parts of a page.
pub(crate) const PARTS: f32 = 18.0;

/// The space between the name of a field and the field, or of a thing and what is said of it.
pub(crate) const NAMED: f32 = 6.0;

/// How far in a [`row`](super::row) what it shows starts: the title of a list takes it, to start on the same vertical.
pub(crate) const ROW: f32 = 12.0 + EDGE;

/// The space inside a surface, such as the [`waits`](super::waits) that has a place that scrolls: this place takes it,
/// so that it cuts no ring of what it holds.
pub(crate) fn inside() -> f32 {
    sizes().surface
}

/// How far in an [`entry`](super::entry) of the side bar what it shows starts, as in a [`filter`](super::filter): what
/// is beside them in the bar takes it, to start on the same vertical.
pub(crate) fn entry_inset() -> f32 {
    sizes().entry.pad + EDGE
}
