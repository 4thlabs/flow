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
/// `asking`, and with its pause, `stuck`. What acts on the run is on its first line, beside where the run is, or beside
/// the way `back` once it is alone in the window: its title has the whole width below.
pub(crate) fn run(
    place: Place,
    back: ButtonElement,
    asking: Memo<Option<Asking>>,
    stuck: Memo<Option<Stuck>>,
) -> (View, View) {
    let Place {
        is_seen,
        is_compact,
        layout,
    } = place;
    let (area, panels) = (component_ref::<DockArea>(), element_ref());
    let is_open = computed(|| store::open_run().is_some());
    let acts = view()
        .flex_row()
        .items_center()
        .flex_shrink(0.0)
        .gap(px(8.0))
        .child(when(
            move || is_open.get(),
            move || dock::menu(area, panels, layout),
        ))
        .child(end::end());
    // Both forms are always there, one of them hidden: the way back is made once.
    let only = move |compact: bool, shown: AnyElement| {
        view()
            .style_when(move || is_compact.get() != compact, |style| style.hidden())
            .child(shown)
    };
    let line = view()
        .flex_row()
        .items_start()
        .gap(px(24.0))
        .child(
            look::bar_line(
                view()
                    .child(only(true, back.into_element()))
                    .child(only(false, dynamic(place_of).into_element())),
            )
            .flex_1()
            .min_w(px(0.0)),
        )
        .child(look::bar_line(acts).flex_shrink(0.0));
    let top = view()
        .px(px(look::MARGIN))
        .pb(px(BELOW))
        .child(only(true, dynamic(place_of).into_element()))
        .child(dynamic(|| store::open_run().map(|run| heading(&run))));

    let below = view()
        .flex_grow(1.0)
        .child(top)
        .child(question::question(asking))
        .child(paused::paused(stuck))
        .child(when(
            move || is_open.get(),
            move || dock::dock(area, panels, layout, is_seen),
        ));

    (line, below)
}

/// Where the open run is, in `quiet`: its repository and its subject, then its workflow. Else what to do.
fn place_of() -> Text {
    look::aside(match store::open_run() {
        Some(run) => format!("{} {}, workflow {}", run.repo, run.subject, run.workflow),
        None => "Open a run to see it here.".to_owned(),
    })
}

/// The heading of the run: what it is called, big, then what it does and for how long, in its tone.
fn heading(run: &Run) -> impl IntoElement + use<> {
    let ink = colour(tone(&run.status));
    let now = {
        let run = run.clone();

        move || match age(&run.since, clock::now_ms()) {
            Some(age) => format!("{}, for {age}", doing(&run)),
            None => doing(&run),
        }
    };

    view()
        .child(look::title(called(run).to_owned()).mt(px(4.0)))
        .child(look::name(now).mt(px(look::NAMED)).text_color(ink))
}
