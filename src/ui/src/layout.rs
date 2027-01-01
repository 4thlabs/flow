//! How the user laid out the window, kept in the app's storage, nsh's, for the next time the UI opens, beside the
//! token. What cannot be read there is as if it was not: the UI begins with its own.

use nsh_core::storage::Storage;

use crate::columns::Width;

/// The key of the widths of the columns in the storage.
const WIDTHS: &str = "widths";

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
