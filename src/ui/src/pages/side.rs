//! The side bar: the mark, the button that opens the start of a run, the menu of the sections of the page, the
//! repositories of the runs, which filter them, and at its bottom the places taken and the state of the stream.

mod places;

use nsh_base::{ButtonElement, radio_group, tabs};
use nsh_core::geometry::Axis;
use nsh_core::platform::InputModality;
use nsh_core::prelude::*;

use crate::columns::{Column, Room};
use crate::components::stream;
use crate::look;
use crate::runs::{repositories, waiting};
use crate::store;

use places::places;

/// A section of the page, which an entry of the menu opens, but the start of a run, which has a button of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    /// The runs, and the open one.
    Runs,
    /// The workflows that flow lists.
    Workflows,
    /// The settings.
    Settings,
    /// The start of a run.
    Start,
}

impl Section {
    /// The sections of the menu, in its order.
    const MENU: [Self; 3] = [Self::Runs, Self::Workflows, Self::Settings];

    /// The name of its entry, or of its button.
    fn name(self) -> &'static str {
        match self {
            Self::Runs => "Runs",
            Self::Workflows => "Workflows",
            Self::Settings => "Settings",
            Self::Start => "New run",
        }
    }

    /// The path of its icon, in a box of 18 points, drawn with a line.
    fn icon(self) -> &'static str {
        match self {
            Self::Runs => "M2 5H16M2 9H16M2 13H10",
            Self::Workflows => {
                "M4 6a2 2 0 1 0 0-4a2 2 0 1 0 0 4M14 16a2 2 0 1 0 0-4a2 2 0 1 0 0 4M4 6V10a4 4 0 0 0 4 4H12"
            }
            Self::Settings => "M2 5H9M13 5H16M11 3V7M2 13H5M9 13H16M7 11V15",
            Self::Start => "M9 3.5V14.5M3.5 9H14.5",
        }
    }

    /// How many of its things wait for the user, which its entry shows while there are.
    fn waits(self) -> usize {
        match self {
            Self::Runs => waiting(&store::runs()),
            Self::Workflows | Self::Settings | Self::Start => 0,
        }
    }

    /// The column that shows it alone on a compact window: the runs, or its page, in the last column.
    fn column(self) -> Column {
        match self {
            Self::Runs => Column::Runs,
            Self::Workflows | Self::Settings | Self::Start => Column::Open,
        }
    }

    /// Opens it in `section`, and shows it in `column`, on a compact window.
    fn open(self, section: Signal<Self>, column: Signal<Column>) {
        section.set(self);
        column.set(self.column());
    }
}

/// The side bar, which opens a section in `section` and checks the repository that filters the runs in `repo`, in a
/// window that has this `room`. On a compact window, where it shows alone in `column`, a press on an entry of the menu,
/// or on `New run`, shows its section. In the place of the runs, `back`, at its top, and a press on a repository show
/// them again too.
pub(crate) fn side(
    section: Signal<Section>,
    repo: Signal<Option<String>>,
    column: Signal<Column>,
    room: Memo<Room>,
    back: ButtonElement,
) -> View {
    view()
        .flex_grow(1.0)
        .gap(px(look::PARTS))
        .px(px(look::SIDE))
        .pt(px(look::TOP))
        .pb(px(16.0))
        .child(back)
        .child(look::mark().mx(px(look::entry_inset())))
        .child(
            look::action(
                |theme| theme.working,
                Some(Section::Start.icon()),
                Section::Start.name(),
            )
            .on_press(move |_: &()| Section::Start.open(section, column)),
        )
        .child(menu(section, column))
        .child(filters(repo, section, column, room))
        .child(
            look::lined()
                .mt(auto())
                .gap(px(8.0))
                .px(px(look::entry_inset()))
                .pb(px(0.0))
                .child(places())
                .child(stream()),
        )
}

/// The menu, nsh-base's tabs: an entry for each section. A press on it opens its section, and shows it in `column`, on
/// a compact window. nsh sends the press for the entry already open too, and for the one an arrow key moves the focus
/// to, with nothing to tell them apart: on a compact window an arrow key opens the next section, as a tab opens its
/// panel, and the button `Menu` is the way back. A radio has no press of its own, so this is the way from the side bar.
fn menu(section: Signal<Section>, column: Signal<Column>) -> impl IntoElement {
    let list = tabs()
        .orientation(Axis::Vertical)
        .accessibility_label("Menu")
        .gap(px(2.0));

    Section::MENU.into_iter().fold(list, |list, shown| {
        let waits = move || shown.waits();

        list.child(
            look::entry(shown.name(), shown.icon(), move || section.get() == shown)
                .accessibility_description(move || {
                    let waits = waits();

                    (waits > 0).then(|| SharedString::from(format!("{waits} wait for you")))
                })
                .on_press(move |_: &()| shown.open(section, column))
                .child(when(move || waits() > 0, move || look::badge(waits))),
        )
    })
}

/// The repositories of the runs, nsh-base's radios: `All`, then each with its number of runs. A press, or an arrow key,
/// checks one in `repo`, and opens the runs in `section`, which `column` shows. On a compact window the side bar stays.
/// With `room` for two columns, it stays for an arrow key, which goes through the repositories: in the place of the
/// runs.
fn filters(
    repo: Signal<Option<String>>,
    section: Signal<Section>,
    column: Signal<Column>,
    room: Memo<Room>,
) -> impl IntoElement {
    let choose = move |chosen: Option<String>| {
        let stays = match room.get_untracked() {
            Room::One => true,
            Room::Two => input_modality() == Some(InputModality::Keyboard),
            Room::Three => false,
        };

        repo.set(chosen);
        section.set(Section::Runs);
        column.set(if stays { Column::Side } else { Column::Runs });
    };

    view()
        .gap(px(2.0))
        .child(
            look::section("Repositories")
                .mx(px(look::entry_inset()))
                .mb(px(look::NAMED)),
        )
        .child(
            radio_group()
                .axis(Axis::Vertical)
                .accessibility_label("Repositories")
                .gap(px(2.0))
                .child(
                    look::filter(
                        || "All".to_owned(),
                        || store::runs().len().to_string(),
                        move || repo.with(Option::is_none),
                    )
                    .on_change(move |_: &bool| choose(None)),
                )
                .child(each(
                    || repositories(&store::runs()),
                    |shown| shown.name.clone(),
                    move |shown, _| {
                        let name = shown.with_untracked(|shown| shown.name.clone());
                        let is_checked = {
                            let name = name.clone();

                            move || repo.with(|repo| repo.as_deref() == Some(name.as_str()))
                        };

                        look::filter(
                            move || shown.with(|shown| shown.shown.clone()),
                            move || shown.with(|shown| shown.runs.to_string()),
                            is_checked,
                        )
                        .on_change(move |_: &bool| choose(Some(name.clone())))
                    },
                )),
        )
}
