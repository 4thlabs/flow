//! The shell of the UI, with no logic of a page: nsh's resizable panels, one for each column: the side bar, the runs,
//! and the open run or the page of another section, the start of a run among them. The three are always there, and the
//! room of the window says which ones show: every one, two, or one at a time on a compact window, where a button goes
//! from one to the next. None is made again as the window changes, so that what the user did in it stays.

use nsh_base::{ResizablePanelElement, TitleBarElement, h_resizable, resizable_panel};
use nsh_core::platform::{InputModality, Lifecycle};
use nsh_core::prelude::*;

use crate::act::Caller;
use crate::columns::{self, Column, OPEN, Room, Width, fitted, given, shows};
use crate::components::{confirm, refusals, search, stream};
use crate::kept::Kept;
use crate::layout::{Layout, Widths};
use crate::look;
use crate::pages::{
    Draft, Place, Section, asking, form, list, run, settings, side, start, stuck, workflows,
};
use crate::runs::holds;
use crate::store::{self, Feed};
use crate::theme::colour;

/// Where the user is, the run that they type, and how they laid out the window. The root makes it, above the shell
/// drawn while flow is called and the one drawn once it has answered, so that nothing of it goes as flow answers.
#[derive(Debug, Clone, Copy)]
pub(crate) struct At {
    /// The section of the page open.
    section: Signal<Section>,
    /// The column that shows on a compact window. Where two hold, the side bar is in the place of the runs while it is
    /// this one.
    column: Signal<Column>,
    draft: Draft,
    layout: Layout,
}

impl At {
    /// At the runs, with nothing typed, in the layout that the user left.
    pub(crate) fn first() -> Self {
        Self {
            section: signal(Section::Runs),
            column: signal(Column::Runs),
            draft: Draft::new(),
            layout: Layout::kept(),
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
        layout,
    } = at;
    let widths = layout.widths;
    // What the user chose, which the views alone read: not flow's. The text of the search, and the repository that
    // filters the runs.
    let typed = signal(String::new());
    let repo = signal(None::<String>);
    // What the user does in a section, which stays while another one is open, or another run.
    let words = Kept::here();
    let (asked, paused, new) = (asking(words.clone()), stuck(words), form(draft));
    let room = computed(columns::room);
    let is_compact = computed(move || room.get() == Room::One);
    let compact = move || is_compact.get();
    let has_runs = computed(move || section.get() == Section::Runs);
    let is_shown =
        move |shown| computed(move || shows(shown, room.get(), column.get(), has_runs.get()));
    let (has_side, has_list, has_open) = (
        is_shown(Column::Side),
        is_shown(Column::Runs),
        is_shown(Column::Open),
    );
    // Whether the side bar is in the place of the runs, as wide as them, until the user chooses something in it or goes
    // back to them.
    let is_folded = computed(move || room.get() == Room::Two && has_runs.get() && has_side.get());
    // Whether someone can see the column of the open run. A column that does not show is kept, with what the user
    // opened in it: what reads flow there stops meanwhile. A window without the focus still shows it. Another section
    // takes the open run away, and its reads with it.
    let is_seen = computed(move || has_open.get() && lifecycle() != Lifecycle::Background);

    // The side bar says where the stream is. Where it does not show, a column open says it while the stream is not
    // live: on a compact window the one that shows, and where two hold, the runs.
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
        if room.get() != Room::One && column.get_untracked() == Column::Side {
            column.set(Column::Runs);
        }
    });

    // The buttons that go from the runs to the side bar in their place, and back. One that a key pressed goes as the
    // other one comes: the keys go on from it.
    let (to_side, to_runs) = (element_ref(), element_ref());

    // nsh follows what the user acts with from the first time that it is asked: before the first press, then.
    untracked(input_modality);

    let go = move |to: Column| {
        column.set(to);

        if input_modality() == Some(InputModality::Keyboard) {
            match to {
                Column::Side => to_runs.focus(),
                Column::Runs | Column::Open => to_side.focus(),
            }
        }
    };

    effect(move || {
        if is_folded.get() {
            // Escape goes back where nothing above takes it: a dialog, or a list that is open, closes first.
            on_back_press(move || {
                go(Column::Runs);
                true
            });
        }
    });

    let side_width = computed(move || match is_folded.get() {
        true => Width::Runs,
        false => Width::Side,
    });
    // The widths of the columns that show at the left of the last one, in their order.
    let of_columns = computed(move || {
        let side = has_side.get().then(|| side_width.get());

        side.into_iter()
            .chain(has_list.get().then_some(Width::Runs))
            .collect::<Vec<_>>()
    });
    let showing =
        computed(move || of_columns.with(|show| fitted(widths.get(), show, window().width.0)));
    let sized = move |shown, width| resized(shown, width, room, showing);

    // On a compact window, the way back from the last column: to the runs from the run open, else to the side bar.
    let back = move || match section.get() {
        Section::Runs => look::way("Runs", 0.0).on_press(move |_: &()| column.set(Column::Runs)),
        Section::Start | Section::Workflows | Section::Settings => {
            look::way("Menu", 0.0).on_press(move |_: &()| column.set(Column::Side))
        }
    };
    let back_to_runs = look::way("Runs", look::entry_inset())
        .element_ref(&to_runs)
        .on_press(move |_: &()| go(Column::Runs));
    let side_bar = view()
        .child(
            look::bar_line(back_to_runs)
                .style_when(move || !is_folded.get(), |style| style.hidden()),
        )
        .child(look::bar_line(look::mark().mx(px(look::entry_inset()))));
    let runs_bar = view()
        .child(when(
            move || room.get() != Room::Three,
            move || {
                look::bar_line(
                    look::way("Menu", look::ROW)
                        .element_ref(&to_side)
                        .on_press(move |_: &()| go(Column::Side)),
                )
                .mb(px(look::NAMED))
            },
        ))
        .child(search(typed));
    let runs = view()
        .flex_grow(1.0)
        .gap(px(look::PARTS))
        .px(px(look::SIDE))
        .pt(px(look::BELOW_BAR))
        .pb(px(look::MARGIN))
        .child(when(
            move || room.get() != Room::Three && is_cut(),
            || view().px(px(look::ROW)).child(stream()),
        ))
        .child(list(typed, repo, column));
    // Each section has a page of its own, which begins at its top. The one of the runs is as high as the window, and
    // its parts scroll on their own, from one edge of the column to the other.
    let open = dynamic(move || {
        let name = section.get().name();
        // The bar of a page, which its title is in, and what is below it.
        let titled = |shown: AnyElement| {
            let bar = view()
                .child(when(compact, move || look::bar_line(back())))
                .child(look::bar_line(look::title(name)));

            (
                bar,
                view()
                    .px(px(look::MARGIN))
                    .pt(px(look::BELOW_BAR))
                    .child(shown),
            )
        };
        let (bar, shown) = match section.get() {
            Section::Runs => {
                let place = Place {
                    is_seen,
                    is_compact,
                    layout,
                };

                run(place, back(), asked, paused)
            }
            Section::Start => titled(start(new).into_element()),
            Section::Workflows => titled(workflows().into_element()),
            Section::Settings => titled(settings().into_element()),
        };
        let stream = || view().px(px(look::MARGIN)).child(stream());
        let is_run = section.get() == Section::Runs;

        page(
            "open",
            look::bar(look::MARGIN, bar),
            scroll(),
            colour(|theme| theme.ground),
            view()
                .flex_grow(1.0)
                .pb(px(if is_run { 0.0 } else { look::MARGIN }))
                .gap(px(12.0))
                .child(when(cut, stream))
                .child(shown),
        )
    });
    let columns = h_resizable()
        .flex_1()
        .handle_accessibility_label("Resize the columns")
        .handle_style(look::hairline)
        .handle_thumb_class(look::THUMB)
        .handle_thumb_style(look::thumb)
        .on_resize(move |sizes: &Vec<Points>| {
            let sizes: Vec<f32> = sizes.iter().map(|size| size.0).collect();
            let wide = window().width.0;
            let to_keep = of_columns.with(|show| given(widths.get(), show, wide, &sizes));

            layout.set_widths(to_keep);
        })
        .child(sized(has_side, side_width).child(page(
            "side",
            look::bar(look::SIDE, side_bar),
            scroll().scrollbar(look::bars_by_a_line()),
            colour(|theme| theme.well),
            side(section, repo, column, room),
        )))
        .child(sized(has_list, computed(|| Width::Runs)).child(page(
            "runs",
            look::bar(look::SIDE, runs_bar),
            scroll().scrollbar(look::bars_by_a_line()),
            colour(|theme| theme.ground),
            runs,
        )))
        .child(
            resizable_panel()
                .visible(move || has_open.get())
                .min_size(px(OPEN))
                .child(open),
        );

    look::root()
        .child(columns)
        .child(refusals())
        .children(use_context::<Caller>().map(|caller| confirm(caller.asked())))
}

/// A panel that shows while it is `shown`, as wide as its `width` among those `showing`, which the window has room for:
/// nsh has none to take back. On a window with the `room` of one column, it takes all of it.
fn resized(
    shown: Memo<bool>,
    width: Memo<Width>,
    room: Memo<Room>,
    showing: Memo<Widths>,
) -> ResizablePanelElement {
    resizable_panel()
        .visible(move || shown.get())
        .size(move || Some(px(width.get().of(showing.get()))))
        .min_size(move || px(width.get().least()))
        .max_size(move || (room.get() != Room::One).then(|| px(width.get().most())))
}

/// What a column shows, named `id` for the tests: on `ground`, its `bar`, which stays on top, then its `content`, which
/// scrolls on its own in `column` and grows to the height left at least.
fn page(
    id: &str,
    bar: TitleBarElement,
    column: Scroll,
    ground: AdaptiveColor,
    content: View,
) -> View {
    view()
        .test_id(id)
        .flex_1()
        .bg(ground)
        .text_color(colour(|theme| theme.text))
        .child(bar)
        .child(column.flex_1().child(content))
}

#[cfg(test)]
mod tests;
