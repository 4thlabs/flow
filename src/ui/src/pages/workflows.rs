//! The page of the workflows: those that flow lists, each with what it is for, or why flow refuses it.

use flow_api::WorkflowSummary;
use nsh_core::prelude::*;

use crate::components::listed;
use crate::look;
use crate::theme::colour;

/// The page, on what flow lists of its workflows.
pub(crate) fn workflows() -> impl IntoElement {
    view()
        .max_w(px(860.0))
        .gap(px(18.0))
        .child(look::title("Workflows"))
        .child(
            listed(|workflows| view().children(workflows.into_iter().map(workflow))).gap(px(18.0)),
        )
}

/// A workflow, over a line: its name, then what it is for, in `quiet`, then why flow refuses it, in full, in
/// `attention`.
fn workflow(workflow: WorkflowSummary) -> View {
    look::lined()
        .gap(px(4.0))
        .child(
            text(workflow.name)
                .text_size(px(18.0))
                .font_weight(FontWeight::BOLD),
        )
        .children(
            workflow
                .description
                .map(|description| text(description).text_color(colour(|theme| theme.quiet))),
        )
        .children(
            workflow
                .refused
                .map(|why| text(why).text_color(colour(|theme| theme.attention))),
        )
}
