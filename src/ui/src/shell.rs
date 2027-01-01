//! The shell of the UI, with no logic of a page: nsh's split view, whose three columns are the side bar, the runs and
//! the open run, or two, the side bar and the page of another section, the start of a run among them. On a compact
//! window it shows one column at a time, and a button goes from one to the next. On one with no room for three, the runs
//! and the open run show, and the side bar takes the place of the runs when the user asks for it.

use nsh_base::{ColumnVisibility, SplitColumnWidth, nav_page, nav_stack, split_view};
use nsh_core::element::NavPage;
use nsh_core::platform::{Lifecycle, SizeClass};
use nsh_core::prelude::*;

use crate::act::Caller;
use crate::components::{confirm, refusals, search, stream};
use crate::kept::Kept;
use crate::look;
use crate::pages::{
    Draft, Place, Section, asking, form, list, run, settings, side, start, stuck, workflows,
};
use crate::runs::holds;
use crate::store::{self, Feed};
use crate::theme::colour;

/// The width of the side bar, and the one of the runs, those of the mock-up. The open run takes the rest.
const SIDEBAR: f32 = 224.0;
const CONTENT: f32 = 300.0;

/// The width that the open run, or the page of another section, always has beside another column.
const OPEN: f32 = 300.0;

/// The line that nsh leaves between the runs and the open run.
const LINE: f32 = 1.0;

/// The width from which a window has room for the side bar, the runs and the open run.
const THREE: f32 = 900.0;

/// How many columns the window has room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Room {
    /// One at a time: nsh's compact window.
    One,
    /// The runs and the open run, or the side bar and the page of another section.
    Two,
    /// Every one.
    Three,
}

/// The room of the window.
fn room() -> Room {
    if horizontal_size_class() == SizeClass::Compact {
        Room::One
    } else if window().width.0 < THREE {
        Room::Two
    } else {
        Room::Three
    }
}

/// The widest that the user may pull the side bar, and the runs, in a `window` with this `room` that shows `section`,
/// so that what is beside them keeps [`OPEN`]. With the three columns, each has half of what the window has to spare:
/// the two hold together, whichever is pulled first, and as the window narrows.
fn widest(window: f32, room: Room, section: Section) -> (f32, f32) {
    if section == Section::Runs && room == Room::Three {
        let spare = (window - SIDEBAR - CONTENT - LINE - OPEN) / 2.0;

        (SIDEBAR + spare, CONTENT + spare)
    } else {
        (window - OPEN, window - LINE - OPEN)
    }
}

/// Where the user is, and the run that they type. The root makes it, above the shell drawn while flow is called and the
/// one drawn once it has answered, so that nothing of it goes as flow answers.
#[derive(Debug, Clone, Copy)]
pub(crate) struct At {
    /// The section of the page open.
    section: Signal<Section>,
    /// The column on a compact window, where one shows. Where two hold, `All` is the side bar in the place of the runs.
    /// A window with room for the three leaves them to the platform: every one, and on iOS what the user shows.
    column: Signal<ColumnVisibility>,
    draft: Draft,
}

impl At {
    /// At the runs, with nothing typed.
    pub(crate) fn first() -> Self {
        Self {
            section: signal(Section::Runs),
            column: signal(ColumnVisibility::DoubleColumn),
            draft: Draft::new(),
        }
    }
}

/// The shell, where the user is `at`, on what the store holds, and above it the refusals of flow, then what is asked
/// before an action. Opening a run only reads, so it works while the stream is lost: what changes flow takes nothing
/// then.
pub(crate) fn shell(at: At) -> impl IntoElement {
    let At {
        section,
        column,
        draft,
    } = at;
    // What the user chose, which the views alone read: not flow's. The text of the search, and the repository that
    // filters the runs.
    let typed = signal(String::new());
    let repo = signal(None::<String>);
    // What the user does in a section, which stays while another one is open, or another run.
    let words = Kept::here();
    let (asked, paused, new) = (asking(words.clone()), stuck(words), form(draft));
    let room = computed(room);
    let compact = move || room.get() == Room::One;
    // Whether someone can see the column of the open run. nsh keeps a column that does not show, with what the user
    // opened in it: what reads flow there stops meanwhile. A window without the focus still shows it. Another section
    // takes the open run away, and its reads with it.
    let is_seen = computed(move || {
        let is_shown = !compact() || column.get() == ColumnVisibility::DetailOnly;

        is_shown && lifecycle() != Lifecycle::Background
    });

    // The side bar says where the stream is. Where it does not show, a column open says it while the stream is not live:
    // on a compact window the one that shows, and where two hold, the runs.
    let is_cut = || store::feed() != Feed::Live;
    let cut = move || compact() && is_cut();

    // A repository that no run has any more is chosen no more, so that it does not come back with a run of it.
    effect(move || {
        let gone = repo.with(|repo| {
            repo.as_deref()
                .is_some_and(|repo| !holds(&store::runs(), repo))
        });

        if gone {
            repo.set(None);
        }
    });

    // The side bar takes the place of the runs only where the user asks for it: shown on a compact window, or open as
    // the window gets room for three columns, it does not come there by itself.
    effect(move || {
        if room.get() != Room::One && column.get_untracked() == ColumnVisibility::All {
            column.set(ColumnVisibility::DoubleColumn);
        }
    });

    // A column of the split view is given once: a section with no column of its own between the side bar and the
    // detail leaves it out, so the view is made again as the section changes.
    let frame = dynamic(move || {
        let shown = section.get();
        // On a compact window, the way back from the detail: to the runs from the run open, else to the side bar.
        let back = move || match shown {
            Section::Runs => look::way("Runs", 0.0)
                .on_press(move |_: &()| column.set(ColumnVisibility::DoubleColumn)),
            Section::Start | Section::Workflows | Section::Settings => {
                look::way("Menu", 0.0).on_press(move |_: &()| column.set(ColumnVisibility::All))
            }
        };
        let detail = match shown {
            Section::Runs => run(is_seen, asked, paused).into_element(),
            Section::Start => start(new).into_element(),
            Section::Workflows => workflows().into_element(),
            Section::Settings => settings().into_element(),
        };
        // Whether the side bar has no column of its own, and takes the place of the runs in theirs.
        let is_folded = move || shown == Section::Runs && room.get() == Room::Two;
        let columns = split_view()
            .flex_1()
            .sidebar_width(move || {
                let (most, _) = widest(window().width.0, room.get(), shown);

                SplitColumnWidth::new().ideal(px(SIDEBAR)).max(px(most))
            })
            .content_width(move || {
                let (_, most) = widest(window().width.0, room.get(), shown);

                SplitColumnWidth::new().ideal(px(CONTENT)).max(px(most))
            })
            .column_visibility(move || {
                Some(match room.get() {
                    Room::One => column.get(),
                    Room::Two if shown == Section::Runs => ColumnVisibility::DoubleColumn,
                    Room::Two | Room::Three => ColumnVisibility::Automatic,
                })
            })
            .on_column_visibility_change(move |shown: &ColumnVisibility| column.set(*shown))
            .sidebar(nav_stack().child(page(
                "side",
                scroll().scrollbar(look::bars_by_a_line()),
                colour(|theme| theme.well),
                side(section, repo, column, Place::Column),
            )))
            .detail(
                nav_stack().child(page(
                    "open",
                    scroll(),
                    colour(|theme| theme.ground),
                    view()
                        .flex_grow(1.0)
                        .px(px(look::MARGIN))
                        .pt(px(look::TOP))
                        .pb(px(look::MARGIN))
                        .gap(px(12.0))
                        .child(when(cut, stream))
                        .child(when(compact, back))
                        .child(detail),
                )),
            );

        match shown {
            Section::Runs => {
                let runs = page(
                    "runs",
                    scroll().scrollbar(look::bars_by_a_line()),
                    colour(|theme| theme.ground),
                    view()
                        .flex_grow(1.0)
                        .gap(px(look::PARTS))
                        .px(px(look::SIDE))
                        .pt(px(look::TOP))
                        .pb(px(look::MARGIN))
                        .child(when(
                            move || room.get() != Room::Three && is_cut(),
                            || view().px(px(look::ROW)).child(stream()),
                        ))
                        .child(when(
                            move || room.get() != Room::Three,
                            move || {
                                look::way("Menu", look::ROW)
                                    .on_press(move |_: &()| column.set(ColumnVisibility::All))
                            },
                        ))
                        .child(search(typed))
                        .child(list(typed, repo, column)),
                );
                // A page above the runs, which keeps them as they are below, and which Escape takes away.
                let menu = when(
                    move || is_folded() && column.get() == ColumnVisibility::All,
                    move || {
                        page(
                            "menu",
                            scroll().scrollbar(look::bars_by_a_line()),
                            colour(|theme| theme.well),
                            side(section, repo, column, Place::Runs),
                        )
                        .on_dismiss(move || column.set(ColumnVisibility::DoubleColumn))
                    },
                );

                columns.content(nav_stack().child(runs).child(menu))
            }
            Section::Start | Section::Workflows | Section::Settings => columns,
        }
    });

    look::root()
        // nsh leaves a point between the runs and the open run, where this shows: the one line between them.
        .bg(colour(|theme| theme.line))
        .child(frame)
        .child(refusals())
        .children(use_context::<Caller>().map(|caller| confirm(caller.asked())))
}

/// The page of a column of the split view, named `id` for the tests: on `ground`, with no header, it scrolls on its own
/// in `column`, and its `content` grows to its height at least.
fn page(id: &str, column: Scroll, ground: AdaptiveColor, content: View) -> NavPage {
    nav_page().header_visible(false).child(
        column
            .test_id(id)
            .flex_1()
            .bg(ground)
            .text_color(colour(|theme| theme.text))
            .child(content),
    )
}

#[cfg(test)]
mod tests;
