//! The columns of the shell: which ones show, for the room that the window has, and the widths that the user gives
//! them.

use nsh_core::platform::SizeClass;
use nsh_core::prelude::*;

use crate::layout::Widths;

/// The width from which a window has room for the side bar, the runs and the open run.
const THREE: f32 = 900.0;

/// The width that the open run, or the page of another section, always has beside another column.
pub(crate) const OPEN: f32 = 300.0;

/// A column of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Column {
    /// The side bar.
    Side,
    /// The runs.
    Runs,
    /// The open run, or the page of another section.
    Open,
}

/// How many columns the window has room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Room {
    /// One at a time: nsh's compact window.
    One,
    /// The runs and the open run, or the side bar and the page of another section.
    Two,
    /// Every one.
    Three,
}

/// The room of the window.
pub(crate) fn room() -> Room {
    if horizontal_size_class() == SizeClass::Compact {
        Room::One
    } else if window().width.0 < THREE {
        Room::Two
    } else {
        Room::Three
    }
}

/// Whether `column` shows in a window with this `room`, where the user is `at` a column. `has_runs` says whether the
/// section open has the column of the runs: another one has the side bar and its page.
pub(crate) fn shows(column: Column, room: Room, at: Column, has_runs: bool) -> bool {
    // A section with no runs shows its page in their place.
    let at = if at == Column::Runs && !has_runs {
        Column::Open
    } else {
        at
    };

    match (room, column) {
        (Room::One, _) => column == at,
        (_, Column::Open) => true,
        (Room::Two, Column::Side) => !has_runs || at == Column::Side,
        (Room::Two, Column::Runs) => has_runs && at != Column::Side,
        (Room::Three, Column::Side) => true,
        (Room::Three, Column::Runs) => has_runs,
    }
}

/// A width that the user gives by the line at the right of a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Width {
    /// The one of the side bar, in its own column.
    Side,
    /// The one of the runs, and of the side bar while it takes their place: the open run then stays as it is.
    Runs,
}

impl Width {
    /// The width to begin with.
    pub(crate) const fn first(self) -> f32 {
        match self {
            Self::Side => 224.0,
            Self::Runs => 300.0,
        }
    }

    /// The least it gets.
    pub(crate) const fn least(self) -> f32 {
        match self {
            Self::Side => 180.0,
            Self::Runs => 240.0,
        }
    }

    /// The most it gets.
    pub(crate) const fn most(self) -> f32 {
        match self {
            Self::Side => 360.0,
            Self::Runs => 520.0,
        }
    }

    /// Whether the user can give it `points`.
    pub(crate) fn takes(self, points: f32) -> bool {
        (self.least()..=self.most()).contains(&points)
    }

    /// It, among `widths`.
    pub(crate) fn of(self, widths: Widths) -> f32 {
        match self {
            Self::Side => widths.side,
            Self::Runs => widths.runs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The side bar, the runs and the last column, as they show.
    fn shown(room: Room, at: Column, has_runs: bool) -> [bool; 3] {
        [Column::Side, Column::Runs, Column::Open].map(|column| shows(column, room, at, has_runs))
    }

    #[test]
    fn a_window_shows_the_columns_that_it_has_room_for() {
        use Column::{Open, Runs, Side};

        assert_eq!(shown(Room::One, Side, true), [true, false, false]);
        assert_eq!(shown(Room::One, Runs, true), [false, true, false]);
        assert_eq!(shown(Room::One, Open, true), [false, false, true]);
        assert_eq!(shown(Room::One, Runs, false), [false, false, true]);

        assert_eq!(shown(Room::Two, Side, true), [true, false, true]);

        for at in [Runs, Open] {
            assert_eq!(shown(Room::Two, at, true), [false, true, true], "{at:?}");
        }

        for at in [Side, Runs, Open] {
            assert_eq!(shown(Room::Two, at, false), [true, false, true], "{at:?}");
            assert_eq!(shown(Room::Three, at, true), [true, true, true], "{at:?}");
            assert_eq!(shown(Room::Three, at, false), [true, false, true], "{at:?}");
        }
    }
}
