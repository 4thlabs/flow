//! The columns of the shell: which ones show, for the room that the window has, and the widths that the user gives
//! them.

use nsh_core::platform::SizeClass;
use nsh_core::prelude::*;

use crate::layout::Widths;

/// The width from which a window has room for the side bar, the runs and the open run.
const THREE: f32 = 900.0;

/// The width that the open run, or the page of another section, always has beside another column.
pub(crate) const OPEN: f32 = 300.0;

/// The room that nsh leaves between two columns, where the line shows.
const LINE: f32 = 1.0;

/// Under this, two widths are the same one on the screen: nsh measures a column once it is laid out.
const SAME: f32 = 0.5;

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

/// The widths that show of the `kept` ones, for the columns that `show` at the left of the last one, in a window
/// `wide`. Where the last one would get less than [`OPEN`], the runs give way first, down to their least, then the side
/// bar.
pub(crate) fn fitted(kept: Widths, show: &[Width], wide: f32) -> Widths {
    let taken: f32 = show.iter().map(|width| width.of(kept) + LINE).sum();
    let mut over = taken + OPEN - wide;
    let mut fitted = kept;

    for width in [Width::Runs, Width::Side] {
        if over > 0.0 && show.contains(&width) {
            let now = width.of(kept);

            fitted = fitted.with(width, now - over);
            over -= now - width.of(fitted);
        }
    }

    fitted
}

/// The widths to keep once the user has pulled a line, which gives the columns that `show` the `sizes`, in their order.
/// The column of the line takes its own. The other one keeps the width that the user chose for it, as long as what
/// shows is the same: it only gave way to the window, and has that width again with the room.
pub(crate) fn given(kept: Widths, show: &[Width], wide: f32, sizes: &[f32]) -> Widths {
    let before = fitted(kept, show, wide);
    let pulled: Vec<(Width, f32)> = show.iter().copied().zip(sizes.iter().copied()).collect();
    let is_shown = |widths: Widths| {
        let fitted = fitted(widths, show, wide);

        pulled
            .iter()
            .all(|&(width, size)| (width.of(fitted) - size).abs() < SAME)
    };
    let Some(&(first, size)) = pulled
        .iter()
        .find(|&&(width, size)| (width.of(before) - size).abs() >= SAME)
    else {
        return kept;
    };
    let alone = kept.with(first, size);

    if is_shown(alone) {
        return alone;
    }

    pulled
        .iter()
        .fold(kept, |widths, &(width, size)| widths.with(width, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The widths of the side bar and of the runs.
    fn widths(side: f32, runs: f32) -> Widths {
        Widths { side, runs }
    }

    #[test]
    fn the_runs_give_way_to_the_window_then_the_side_bar() {
        let both = [Width::Side, Width::Runs];

        for (kept, wide, shown) in [
            (widths(224.0, 300.0), 1440.0, widths(224.0, 300.0)),
            (widths(360.0, 520.0), 1182.0, widths(360.0, 520.0)),
            (widths(360.0, 520.0), 1000.0, widths(360.0, 338.0)),
            (widths(360.0, 520.0), 902.0, widths(360.0, 240.0)),
            (widths(360.0, 300.0), 900.0, widths(358.0, 240.0)),
        ] {
            assert_eq!(fitted(kept, &both, wide), shown, "{kept:?} in {wide}");
        }

        // The one that shows alone beside the last column gives way, and the other stays.
        let kept = widths(360.0, 520.0);

        assert_eq!(
            fitted(kept, &[Width::Runs], 700.0),
            widths(360.0, 399.0),
            "the runs"
        );
        assert_eq!(
            fitted(kept, &[Width::Side], 600.0),
            widths(299.0, 520.0),
            "the side bar"
        );
    }

    #[test]
    fn a_line_pulled_keeps_what_the_user_chose_for_the_column_that_only_gave_way() {
        let both = [Width::Side, Width::Runs];
        let kept = widths(360.0, 520.0);

        for (wide, sizes, to_keep) in [
            // With the room for both, each one that changed is kept.
            (1440.0, [300.0, 520.0], widths(300.0, 520.0)),
            (1440.0, [360.0, 400.0], widths(360.0, 400.0)),
            // The runs gave way: the side bar is pulled, and they keep the width chosen for them.
            (900.0, [308.0, 290.0], widths(308.0, 520.0)),
            (1000.0, [360.0, 278.0], widths(360.0, 278.0)),
            // The line of the runs pushes the side bar once they are at their least: both show as they were left.
            (1000.0, [300.0, 240.0], widths(300.0, 240.0)),
            (1000.0, [360.0, 338.0], kept),
        ] {
            assert_eq!(given(kept, &both, wide, &sizes), to_keep, "{sizes:?}");
        }

        // What the side bar takes from the runs, where nothing gave way, they gave for good.
        let kept = widths(224.0, 300.0);

        assert_eq!(
            given(kept, &both, 1440.0, &[264.0, 260.0]),
            widths(264.0, 260.0)
        );
        assert_eq!(
            given(kept, &[Width::Runs], 700.0, &[340.0]),
            widths(224.0, 340.0)
        );
    }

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
