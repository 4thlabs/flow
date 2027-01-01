//! The open run, in the last column. The heading that a run alone gives is here: what an open run shows beyond it comes
//! below, each part in a file of its own in `run/`.

mod map;

use flow_api::Run;
use nsh_core::LineHeight;
use nsh_core::prelude::*;

use crate::runs::called;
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

/// What the run is called, then where it is and what it does there.
fn heading(run: &Run) -> impl IntoElement {
    let said = format!(
        "{}, workflow {}. {}, {}",
        run.repo, run.workflow, run.state, run.status
    );

    view()
        .gap(px(6.0))
        .child(
            text(called(run).to_owned())
                .text_size(px(36.0))
                .line_height(LineHeight::Multiple(1.1))
                .font_weight(FontWeight::EXTRA_BOLD),
        )
        .child(text(said).text_color(colour(|theme| theme.quiet)))
}
