//! The look of nsh-base's components in flow, each written once from the theme: nsh gives them none. A part takes its
//! titles, its buttons, its fields, its Markdown, its rows, its tabs, its options and its marks from here, and only
//! lays them out.
//!
//! Every style is made of the colours of the theme, `finish`, at the sizes of the device, `sizes`. They are those of
//! nsh's gallery: the modules that take them say from which of its files.

mod bar;
mod button;
mod choice;
mod diff;
mod dock;
mod dress;
mod field;
mod finish;
mod handle;
mod icon;
mod menu;
mod overlay;
mod row;
mod sizes;
mod space;
mod surface;
#[cfg(test)]
mod tests;
mod text;

pub(crate) use bar::{BELOW_BAR, bar, bar_height, bar_line};
pub(crate) use button::{Fold, Tool, action, close, fold, folds, panels, quiet, tool, tools, way};
pub(crate) use choice::{filter, option};
pub(crate) use diff::{diff, diff_head, diff_inset};
pub(crate) use dock::{bar_end, dock, dragged, tab};
pub(crate) use dress::{bars_by_a_line, dress};
pub(crate) use field::{Step, area, choice, count, field, lines, step, stepper};
pub(crate) use handle::{THUMB, hairline, thumb};
pub(crate) use menu::{apart, item, opens};
pub(crate) use overlay::{card, scrim};
pub(crate) use row::{entry, file, row};
pub(crate) use sizes::finger;
pub(crate) use space::{MARGIN, NAMED, PARTS, ROW, SIDE, TOP, entry_inset, inside};
pub(crate) use surface::{
    badge, dot, dot_by_name, floating, lined, lined_below, lined_right, panel, place, root, thread,
    waits,
};
pub(crate) use text::{
    aside, code, heading, mark, markdown, name, note, plain, section, title, words,
};

/// The features of Overpass Mono that code goes without: `liga` joins `fi` and `ffi`, and `calt` joins `->`, each into
/// one sign of one column, so that what follows on the line would leave its columns.
pub(crate) const UNJOINED: &str = "'liga' off, 'calt' off";

/// The feature of Inter that every text goes without: `calt` draws `->` as an arrow, and a text reads as it was
/// written.
pub(crate) const AS_WRITTEN: &str = "'calt' off";
