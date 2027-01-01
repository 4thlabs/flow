//! The open run, in the last column. The heading that a run alone gives is here: what an open run shows beyond it comes
//! below, each part in a file of its own in `run/`.

mod map;

use flow_api::{Run, Theme};
use nsh_core::LineHeight;
use nsh_core::prelude::*;

use crate::clock;
use crate::runs::{Group, age, called, doing};
use crate::store;
use crate::theme::colour;

/// The open run, or what to do while none is open.
pub(crate) fn run() -> impl IntoElement {
    let quiet = colour(|theme| theme.quiet);

    view()
        .gap(px(6.0))
        .child(dynamic(move || match store::open_run() {
            Some(run) => heading(&run).into_element(),
            None => text("Open a run to see it here.")
                .text_color(quiet)
                .into_element(),
        }))
        .child(map::map())
}

/// The heading of the run: in `quiet`, its repository and its subject, then its workflow; what it is called, big; then
/// what it does and for how long, in the colour of its group: `attention` while it waits, `working` while it is under
/// way, and `quiet` once it arrived.
fn heading(run: &Run) -> impl IntoElement {
    let place = format!("{} {}, workflow {}", run.repo, run.subject, run.workflow);
    let ink = colour(match Group::of(&run.status) {
        Group::Waits => |theme: &Theme| theme.attention,
        Group::UnderWay => |theme: &Theme| theme.working,
        Group::Arrived => |theme: &Theme| theme.quiet,
    });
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
        .child(
            text(called(run).to_owned())
                .mt(px(4.0))
                .text_size(px(27.0))
                .line_height(LineHeight::Multiple(1.2))
                .font_weight(FontWeight::EXTRA_BOLD),
        )
        .child(
            text(now)
                .mt(px(6.0))
                .font_weight(FontWeight::BOLD)
                .text_color(ink),
        )
}
