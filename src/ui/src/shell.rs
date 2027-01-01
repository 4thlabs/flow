//! The shell of the UI, with no logic of a page: nsh's split view, whose three columns are the side bar, the runs and
//! the open run, or two, the side bar and the page of another section, the start of a run among them. On a compact
//! window it shows one column at a time, and a button goes from one to the next.

use nsh_base::{ColumnVisibility, nav_page, nav_stack, split_view};
use nsh_core::element::NavStack;
use nsh_core::platform::{Lifecycle, SizeClass};
use nsh_core::prelude::*;

use crate::components::{refusals, search, stream};
use crate::kept::Kept;
use crate::look;
use crate::pages::{
    Draft, Section, asking, form, list, run, settings, side, start, stuck, workflows,
};
use crate::runs::holds;
use crate::store::{self, Feed};
use crate::theme::colour;

/// The width of the side bar, and the one of the runs, those of the mock-up. The open run takes the rest.
const SIDEBAR: f32 = 224.0;
const CONTENT: f32 = 300.0;

/// Where the user is, and the run that they type. The root makes it, above the shell drawn while flow is called and the
/// one drawn once it has answered, so that nothing of it goes as flow answers.
#[derive(Debug, Clone, Copy)]
pub(crate) struct At {
    /// The section of the page open.
    section: Signal<Section>,
    /// The column on a compact window, where one shows. A regular window leaves the columns to the platform: every one,
    /// and on iOS what the user shows.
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

/// The shell, where the user is `at`, on what the store holds, and the refusals of flow above it. Opening a run only
/// reads, so it works while the stream is lost: what changes flow takes nothing then.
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
    let compact = move || horizontal_size_class() == SizeClass::Compact;
    // Whether someone can see the column of the open run. nsh keeps a column that does not show, with what the user
    // opened in it: what reads flow there stops meanwhile. A window without the focus still shows it. Another section
    // takes the open run away, and its reads with it.
    let is_seen = computed(move || {
        let is_shown = !compact() || column.get() == ColumnVisibility::DetailOnly;

        is_shown && lifecycle() != Lifecycle::Background
    });

    // On a compact window, the side bar, which says where the stream is, is a column away: the one open says it too
    // while the stream is not live.
    let cut = move || compact() && store::feed() != Feed::Live;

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

    // A column of the split view is given once: a section with no column of its own between the side bar and the
    // detail leaves it out, so the view is made again as the section changes.
    let frame = dynamic(move || {
        let shown = section.get();
        // On a compact window, the way back from the detail: to the runs from the run open, else to the side bar.
        let back = move || match shown {
            Section::Runs => {
                look::way("Runs").on_press(move |_: &()| column.set(ColumnVisibility::DoubleColumn))
            }
            Section::Start | Section::Workflows | Section::Settings => {
                look::way("Menu").on_press(move |_: &()| column.set(ColumnVisibility::All))
            }
        };
        let detail = match shown {
            Section::Runs => run(is_seen, asked, paused).into_element(),
            Section::Start => start(new).into_element(),
            Section::Workflows => workflows().into_element(),
            Section::Settings => settings().into_element(),
        };
        let columns = split_view()
            .flex_1()
            .sidebar_width(px(SIDEBAR))
            .content_width(px(CONTENT))
            .column_visibility(move || {
                Some(if compact() {
                    column.get()
                } else {
                    ColumnVisibility::Automatic
                })
            })
            .on_column_visibility_change(move |shown: &ColumnVisibility| column.set(*shown))
            .sidebar(page(
                "side",
                colour(|theme| theme.well),
                side(section, repo, column),
            ))
            .detail(page(
                "open",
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
            ));

        match shown {
            Section::Runs => columns.content(page(
                "runs",
                colour(|theme| theme.ground),
                view()
                    .flex_grow(1.0)
                    .gap(px(look::PARTS))
                    .px(px(look::SIDE))
                    .pt(px(look::TOP))
                    .pb(px(look::MARGIN))
                    .child(when(cut, || view().px(px(look::ROW)).child(stream())))
                    .child(when(compact, move || {
                        look::way("Menu").on_press(move |_: &()| column.set(ColumnVisibility::All))
                    }))
                    .child(search(typed))
                    .child(list(typed, repo, column)),
            )),
            Section::Start | Section::Workflows | Section::Settings => columns,
        }
    });

    look::root()
        // nsh leaves a point between the runs and the open run, where this shows: the one line between them.
        .bg(colour(|theme| theme.line))
        .child(frame)
        .child(refusals())
}

/// A column of the split view, named `id` for the tests: a stack of one page, on `ground`, with no header, which
/// scrolls on its own and whose `content` grows to its height at least.
fn page(id: &str, ground: AdaptiveColor, content: View) -> NavStack {
    nav_stack().child(
        nav_page().header_visible(false).child(
            scroll()
                .test_id(id)
                .flex_1()
                .bg(ground)
                .text_color(colour(|theme| theme.text))
                .child(content),
        ),
    )
}

#[cfg(test)]
mod tests;
