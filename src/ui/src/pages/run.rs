//! The open run, in the last column. The heading that a run alone gives is here: what an open run shows beyond it comes
//! below, each part in a file of its own in `run/`: what ends it at the right of the heading, then its questions or why
//! it is paused, its map, then its tabs.

mod changes;
mod end;
mod findings;
mod map;
mod paused;
mod question;
mod read;
mod story;
mod tabs;

#[cfg(test)]
pub(crate) use changes::drawn as changes;
#[cfg(test)]
pub(crate) use findings::drawn as findings;

use flow_api::Run;
use nsh_core::prelude::*;

use paused::Stuck;
pub(crate) use paused::stuck;
use question::Asking;
pub(crate) use question::asking;

use crate::runs::{age, called, doing, tone};
use crate::store;
use crate::theme::colour;
use crate::{clock, look};

/// The width that the heading takes beside what ends the run when there is room, the one of the mock-up.
const HEADING: f32 = 380.0;

/// The open run, or what to do while none is open, with what the user does with its questions, `asking`, and with its
/// pause, `stuck`. `is_seen` says whether someone can see it: its tabs read flow only then.
pub(crate) fn run(
    is_seen: Memo<bool>,
    asking: Memo<Option<Asking>>,
    stuck: Memo<Option<Stuck>>,
) -> impl IntoElement {
    let quiet = colour(|theme| theme.quiet);

    view()
        .flex_grow(1.0)
        .gap(px(6.0))
        .child(
            // What ends the run goes below its heading when the two do not hold side by side.
            view()
                .flex_row()
                .flex_wrap()
                .items_start()
                .gap_x(px(24.0))
                .gap_y(px(12.0))
                .child(
                    view()
                        .basis(px(HEADING))
                        .flex_grow(1.0)
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .child(dynamic(move || match store::open_run() {
                            Some(run) => heading(&run).into_element(),
                            None => text("Open a run to see it here.")
                                .text_color(quiet)
                                .into_element(),
                        })),
                )
                .child(end::end()),
        )
        .child(question::question(asking))
        .child(paused::paused(stuck))
        .child(map::map())
        .child(tabs::tabs(is_seen))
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
        .child(
            text(place)
                .text_size(px(14.0))
                .text_color(colour(|theme| theme.quiet)),
        )
        .child(look::title(called(run).to_owned()).mt(px(4.0)))
        .child(
            text(now)
                .mt(px(6.0))
                .font_weight(FontWeight::BOLD)
                .text_color(ink),
        )
}
