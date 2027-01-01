//! The look of nsh-base's components in flow, each written once from the theme: nsh gives them none. A part takes its
//! titles, its buttons, its fields, its Markdown, its rows, its tabs, its options and its marks from here, and only
//! lays them out.
//!
//! Every style is made of the colours of the theme, `finish`, at the sizes of the device, `sizes`. They are those of
//! nsh's gallery: the modules that take them say from which of its files.

mod button;
mod choice;
mod diff;
mod dress;
mod field;
mod finish;
mod icon;
mod row;
mod sizes;
mod surface;
mod tabs;
#[cfg(test)]
mod tests;
mod text;

pub(crate) use button::{Fold, action, fold, quiet, way};
pub(crate) use choice::{filter, option};
pub(crate) use diff::{diff, diff_head, diff_inset};
pub(crate) use dress::dress;
pub(crate) use field::{Step, area, choice, count, field, lines, step, stepper};
pub(crate) use row::{entry, file, row};
pub(crate) use surface::{badge, dot, lined, waits};
pub(crate) use tabs::{part, parts};
pub(crate) use text::{aside, body, heading, markdown, note, title, words};

/// The space at the left, at the right and below what a page shows. A part as wide as its column takes it back.
pub(crate) const MARGIN: f32 = 28.0;

/// The features of Overpass Mono that code goes without: `liga` joins `fi` and `ffi`, and `calt` joins `->`, each into
/// one sign of one column, so that what follows on the line would leave its columns.
pub(crate) const UNJOINED: &str = "'liga' off, 'calt' off";
