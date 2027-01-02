//! How the user laid out the window, kept in the app's storage, nsh's, for the next time the UI opens, beside the
//! token: the widths of the columns, and the panels of the open run. What cannot be read there is as if it was not: the
//! UI begins with its own.

use nsh_base::dock::{DockAreaLayout, DockAreaState, PanelKeys, PanelState};
use nsh_core::prelude::*;
use nsh_core::storage::Storage;

use crate::columns::Width;
use crate::panels::{self, Panel};

/// The key of the widths of the columns in the storage.
const WIDTHS: &str = "widths";

/// The key of the panels of the open run in the storage.
const PANELS: &str = "panels";

/// Larger than any window, in points.
const MOST: f32 = 10_000.0;

/// The layout of the window, which the views read.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Layout {
    /// The widths of the columns.
    pub(crate) widths: Signal<Widths>,
    /// The panels of the open run, whichever it is.
    pub(crate) panels: Signal<DockAreaLayout>,
}

impl Layout {
    /// The one that the storage keeps, else the first one.
    pub(crate) fn kept() -> Self {
        let panels = Storage::get_item(PANELS).and_then(|kept| read_panels(&kept));

        Self {
            widths: signal(Widths::kept()),
            panels: signal(panels.unwrap_or_else(panels::first)),
        }
    }

    /// Gives the columns these `widths`, and keeps them for the next time.
    pub(crate) fn set_widths(self, widths: Widths) {
        self.widths.set(widths);
        widths.keep();
    }

    /// Lays the panels out as `panels`, and keeps them for the next time.
    pub(crate) fn set_panels(self, panels: DockAreaLayout) {
        match serde_json::to_string(&panels.to_state(&PanelKeys)) {
            Ok(state) => keep(PANELS, &state),
            Err(why) => log::warn!("the {PANELS} are not kept for the next time: {why}"),
        }

        self.panels.set(panels);
    }

    /// Gives back the first layout, of the panels and of the columns.
    pub(crate) fn reset(self) {
        self.set_widths(Widths::FIRST);
        self.set_panels(panels::first());
    }
}

/// The panels that `kept` lays out, as [`Layout::set_panels`] wrote them: in the middle, one at least of those that the
/// user opens and closes, and no other. The chat has its place at the right, and takes it again if it is missing. nsh
/// reads more than it writes, and what flow does not write is not read here.
fn read_panels(kept: &str) -> Option<DockAreaLayout> {
    let state: DockAreaState = serde_json::from_str(kept).ok()?;
    let right = state.right_dock.as_ref();
    let is_laid_out = has_sizes(&state.center)
        && right.is_none_or(|dock| is_size(dock.size()) && has_sizes(dock.panel()));

    if !is_laid_out || state.left_dock.is_some() || state.bottom_dock.is_some() {
        return None;
    }

    let mut layout = DockAreaLayout::from_state(&state, &mut PanelKeys);
    let has_screens = panels::open(&layout).all(|panel| Panel::of(panel).is_some());

    if !has_screens || panels::open(&layout).next().is_none() {
        return None;
    }

    match &layout.right {
        Some(right) if panels::under(&right.layout).ne([&Panel::Chat.id()]) => return None,
        Some(_) => {}
        None => layout.right = Some(panels::chat()),
    }

    Some(layout)
}

/// Whether every size under `state` is one that a group can have.
fn has_sizes(state: &PanelState) -> bool {
    let sizes = state.info.sizes().into_iter().flatten();

    sizes.copied().all(is_size) && state.children.iter().all(has_sizes)
}

/// Whether a part of a window can have this `size`. nsh writes 0 for a group that has none of its own, and takes what
/// the others leave.
fn is_size(size: Points) -> bool {
    (0.0..=MOST).contains(&size.0)
}

/// The widths that the user gives the side bar and the runs, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Widths {
    pub(crate) side: f32,
    pub(crate) runs: f32,
}

impl Widths {
    /// Those to begin with.
    pub(crate) const FIRST: Self = Self {
        side: Width::Side.first(),
        runs: Width::Runs.first(),
    };

    /// Those that the storage keeps, else the first ones.
    pub(crate) fn kept() -> Self {
        Storage::get_item(WIDTHS)
            .and_then(|kept| Self::read(&kept))
            .unwrap_or(Self::FIRST)
    }

    /// Keeps them for the next time.
    pub(crate) fn keep(self) {
        keep(WIDTHS, &format!("{} {}", self.side, self.runs));
    }

    /// These, with `points` for `width`, within what the user can give it.
    pub(crate) fn with(self, width: Width, points: f32) -> Self {
        let points = points.clamp(width.least(), width.most());

        match width {
            Width::Side => Self {
                side: points,
                ..self
            },
            Width::Runs => Self {
                runs: points,
                ..self
            },
        }
    }

    /// The widths that `kept` says, the one of the side bar then the one of the runs, if the user can give both.
    fn read(kept: &str) -> Option<Self> {
        let (side, runs) = kept.split_once(' ')?;
        let (side, runs) = (side.parse().ok()?, runs.parse().ok()?);

        (Width::Side.takes(side) && Width::Runs.takes(runs)).then_some(Self { side, runs })
    }
}

/// Keeps `value` under `key`. What the storage refuses still holds until the UI closes.
fn keep(key: &str, value: &str) {
    if let Err(full) = Storage::set_item(key, value) {
        log::warn!("the {key} are not kept for the next time: {full}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_are_read_only_when_the_user_can_give_them() {
        let read = Some(Widths {
            side: 200.5,
            runs: 420.0,
        });

        assert_eq!(Widths::read("200.5 420"), read);

        for kept in [
            "",
            "200",
            "200 ",
            "200 420 300",
            "[200,420]",
            "NaN 420",
            "200 inf",
            "179 420",
            "361 420",
            "200 239",
            "200 521",
        ] {
            assert_eq!(Widths::read(kept), None, "{kept:?}");
        }
    }
}
