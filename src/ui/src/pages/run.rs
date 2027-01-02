//! The open run, in the last column. The heading that a run alone gives is here: what an open run shows beyond it comes
//! below, each part in a file of its own in `run/`: what ends it at the right of the heading, then its questions or why
//! it is paused, then its panels, in a dock that takes the rest of the column.

mod changes;
mod details;
mod dock;
mod end;
mod findings;
mod map;
mod paused;
mod question;
mod read;
mod story;
mod waiting;

#[cfg(test)]
pub(crate) use changes::{Pressed, drawn as changes};
#[cfg(test)]
pub(crate) use findings::drawn as findings;

use flow_api::Run;
use nsh_base::ButtonElement;
use nsh_base::dock::DockArea;
use nsh_core::prelude::*;

use paused::Stuck;
pub(crate) use paused::stuck;
use question::Asking;
pub(crate) use question::asking;

use crate::layout::Layout;
use crate::runs::{age, called, doing, tone};
use crate::store;
use crate::theme::colour;
use crate::{clock, look};

/// The space between the heading and what is below it.
const BELOW: f32 = 16.0;

/// Where the open run shows, as the shell knows it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    /// Whether someone can see it: its panels read flow only then.
    pub(crate) is_seen: Memo<bool>,
    /// Whether it is alone in the window.
    pub(crate) is_compact: Memo<bool>,
    /// How the user laid out its panels.
    pub(crate) layout: Layout,
}

/// The open run, or what to do while none is open, where `place` says, with what the user does with its questions,
/// `asking`, and with its pause, `stuck`. Alone in a window, it has the way `back` at its top, and what acts on the run
/// beside it, where the height matters: else, this is at the right of the heading.
pub(crate) fn run(
    place: Place,
    back: ButtonElement,
    asking: Memo<Option<Asking>>,
    stuck: Memo<Option<Stuck>>,
) -> impl IntoElement {
    let Place {
        is_seen,
        is_compact,
        layout,
    } = place;
    let area = component_ref::<DockArea>();
    let is_open = computed(|| store::open_run().is_some());
    let acts = view()
        .row_start(1)
        .col_start(2)
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(when(
            move || is_open.get(),
            move || dock::menu(area, layout),
        ))
        .child(end::end());
    // The heading stays the same view in both places: nothing of it goes as the window changes.
    let top = view()
        .grid()
        .grid_template_columns("minmax(0, 1fr) auto")
        .items_start()
        .gap_x(px(24.0))
        .gap_y(px(10.0))
        .px(px(look::MARGIN))
        .pb(px(BELOW))
        .child(
            view()
                .row_start(1)
                .col_start(1)
                .style_when(move || !is_compact.get(), |style| style.hidden())
                .child(back),
        )
        .child(
            view()
                .row_start(move || if is_compact.get() { 2i16 } else { 1 })
                .col_start(1)
                .col_end(move || if is_compact.get() { 3i16 } else { 2 })
                .min_w(px(0.0))
                .child(dynamic(move || match store::open_run() {
                    Some(run) => heading(&run).into_element(),
                    None => look::aside("Open a run to see it here.").into_element(),
                })),
        )
        .child(acts);

    view()
        .flex_grow(1.0)
        .child(top)
        .child(question::question(asking))
        .child(paused::paused(stuck))
        .child(when(
            move || is_open.get(),
            move || dock::dock(area, layout, is_seen),
        ))
}

/// The heading of the run: in `quiet`, its repository and its subject, then its workflow; what it is called, big; then
/// what it does and for how long, in its tone.
fn heading(run: &Run) -> impl IntoElement {
    let place = format!("{} {}, workflow {}", run.repo, run.subject, run.workflow);
    let ink = colour(tone(&run.status));
    let now = {
        let run = run.clone();

        move || match age(&run.since, clock::now_ms()) {
            Some(age) => format!("{}, for {age}", doing(&run)),
            None => doing(&run),
        }
    };

    view()
        .child(look::aside(place))
        .child(look::title(called(run).to_owned()).mt(px(4.0)))
        .child(look::name(now).mt(px(look::NAMED)).text_color(ink))
}
