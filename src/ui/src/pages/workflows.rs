//! The page of the workflows: those that flow lists, each with what it is for, or why flow refuses it.

use flow_api::{WorkflowSummary, Workflows as _};
use nsh_core::prelude::*;

use crate::act::Caller;
use crate::store::{self, Feed};
use crate::theme::colour;
use crate::{live, look};

/// The page, on what flow lists of its workflows. What flow lists is no part of the stream: it is read as the page
/// opens while the stream is live, and again each time the stream is live again, so that a failure goes with the cut
/// that caused it.
pub(crate) fn workflows() -> impl IntoElement {
    let api = use_context::<Caller>().map(|caller| caller.api().clone());
    let listed = resource(
        || (store::feed() == Feed::Live).then_some(()),
        move |(), _| {
            let api = api.clone();

            async move {
                let Some(api) = api else {
                    return Err("there is no flow to ask".to_owned());
                };

                api.workflows()
                    .list()
                    .await
                    .map_err(|error| live::said(&error))
            }
        },
    );
    let quiet = colour(|theme| theme.quiet);

    view()
        .max_w(px(860.0))
        .gap(px(18.0))
        .child(look::title("Workflows"))
        // nsh keeps the last list after a failure: why the last read failed shows above it.
        .child(dynamic(move || {
            listed.error().map(|why| {
                text(format!("The workflows could not be read: {why}"))
                    .text_color(colour(|theme| theme.attention))
            })
        }))
        .child(dynamic(move || match listed.get() {
            Some(workflows) => Some(
                view()
                    .children(workflows.into_iter().map(workflow))
                    .into_element(),
            ),
            None if listed.error().is_some() => None,
            None => Some(
                text(match listed.loading() {
                    true => "Reading the workflows…",
                    false => "The workflows are read once the stream is live.",
                })
                .text_color(quiet)
                .into_element(),
            ),
        }))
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
