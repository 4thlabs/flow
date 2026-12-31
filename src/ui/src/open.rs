//! The place of the open run, beside the runs. The heading that a run alone gives is here: what an open run shows
//! beyond it comes below.

use flow_api::Run;
use nsh_core::LineHeight;
use nsh_core::prelude::*;

use crate::theme::colour;

/// The open run, which `run` gives, or what to do while none is open. A run that leaves the list closes, as `run`
/// gives none then.
pub(crate) fn open(run: impl Fn() -> Option<Run> + 'static) -> impl IntoElement {
    let quiet = colour(|theme| theme.quiet);

    view()
        .test_id("open")
        .px(px(28.0))
        .pt(px(22.0))
        .gap(px(6.0))
        .child(dynamic(move || match run() {
            Some(run) => heading(&run).into_element(),
            None => text("Open a run to see it here.")
                .text_color(quiet)
                .into_element(),
        }))
}

/// The subject of the run, then where it is and what it does there.
fn heading(run: &Run) -> impl IntoElement {
    let said = format!(
        "{}, workflow {}. {}, {}",
        run.repo, run.workflow, run.state, run.status
    );

    view()
        .gap(px(6.0))
        .child(
            text(run.subject.clone())
                .text_size(px(36.0))
                .line_height(LineHeight::Multiple(1.1))
                .font_weight(FontWeight::EXTRA_BOLD),
        )
        .child(text(said).text_color(colour(|theme| theme.quiet)))
}
