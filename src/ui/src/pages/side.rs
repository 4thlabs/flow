//! The side bar: the mark, the menu of the sections of the page, the repositories of the runs, which filter them, and
//! at its bottom the places taken and the state of the stream.

mod places;
mod stream;

use nsh_base::{ColumnVisibility, radio_group, tabs};
use nsh_core::LineHeight;
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;

use crate::look;
use crate::runs::{chosen, repositories, waiting};
use crate::store;
use crate::theme::colour;

use places::places;
use stream::stream;

/// A section of the page, which an entry of the menu opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    /// The runs, and the open one.
    Runs,
}

impl Section {
    /// The sections, in the order of the menu.
    const ALL: [Self; 1] = [Self::Runs];

    /// The name of its entry.
    fn name(self) -> &'static str {
        match self {
            Self::Runs => "Runs",
        }
    }

    /// How many of its things wait for the user, which its entry shows while there are.
    fn waits(self) -> usize {
        match self {
            Self::Runs => waiting(&store::runs()),
        }
    }
}

/// The side bar, which opens a section in `section` and checks the repository that filters the runs in `repo`. On a
/// compact window, where it shows alone in `column`, a press on an entry or a repository shows the runs.
pub(crate) fn side(
    section: Signal<Section>,
    repo: Signal<Option<String>>,
    column: Signal<ColumnVisibility>,
) -> View {
    let runs_shown = move || column.set(ColumnVisibility::DoubleColumn);

    view()
        .flex_grow(1.0)
        .gap(px(20.0))
        .px(px(12.0))
        .pt(px(20.0))
        .pb(px(16.0))
        .border_r_1()
        .border_r_color(colour(|theme| theme.line))
        .child(
            text("flow")
                .px(px(12.0))
                .text_size(px(26.0))
                .line_height(LineHeight::Multiple(1.0))
                .font_weight(FontWeight::EXTRA_BOLD),
        )
        .child(menu(section, runs_shown))
        .child(filters(repo, runs_shown))
        .child(
            view()
                .mt(auto())
                .gap(px(8.0))
                .px(px(12.0))
                .pt(px(14.0))
                .border_t_1()
                .border_t_color(colour(|theme| theme.line))
                .text_size(px(14.0))
                .text_color(colour(|theme| theme.quiet))
                .child(places())
                .child(stream()),
        )
}

/// The menu, nsh-base's tabs: an entry for each section, which opens it, then calls `then`.
fn menu(section: Signal<Section>, then: impl Fn() + Copy + 'static) -> impl IntoElement {
    let list = tabs()
        .orientation(Axis::Vertical)
        .accessibility_label("Menu")
        .gap(px(2.0));

    Section::ALL.into_iter().fold(list, |list, shown| {
        let waits = move || shown.waits();

        list.child(
            look::entry(shown.name(), move || section.get() == shown)
                .accessibility_description(move || {
                    let waits = waits();

                    (waits > 0).then(|| SharedString::from(format!("{waits} wait for you")))
                })
                .on_press(move |_: &()| {
                    section.set(shown);
                    then();
                })
                .child(when(move || waits() > 0, move || look::badge(waits))),
        )
    })
}

/// The repositories of the runs, nsh-base's radios: `All`, then each with its number of runs. A press checks one in
/// `repo`, then calls `then`.
fn filters(repo: Signal<Option<String>>, then: impl Fn() + Copy + 'static) -> impl IntoElement {
    let checked =
        move || repo.with(|repo| chosen(&store::runs(), repo.as_deref()).map(str::to_owned));

    view()
        .gap(px(2.0))
        .child(
            text("Repositories")
                .mx(px(12.0))
                .mb(px(6.0))
                .text_size(px(13.0))
                .font_weight(FontWeight::BOLD)
                .text_color(colour(|theme| theme.quiet)),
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
                        move || checked().is_none(),
                    )
                    .on_change(move |_: &bool| {
                        repo.set(None);
                        then();
                    }),
                )
                .child(each(
                    || repositories(&store::runs()),
                    |shown| shown.name.clone(),
                    move |shown, _| {
                        let name = shown.with_untracked(|shown| shown.name.clone());
                        let is_checked = {
                            let name = name.clone();

                            move || checked().is_some_and(|checked| checked == name)
                        };

                        look::filter(
                            move || shown.with(|shown| shown.shown.clone()),
                            move || shown.with(|shown| shown.runs.to_string()),
                            is_checked,
                        )
                        .on_change(move |_: &bool| {
                            repo.set(Some(name.clone()));
                            then();
                        })
                    },
                )),
        )
}
