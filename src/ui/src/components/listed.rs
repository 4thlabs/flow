//! The workflows that flow lists, which two pages show: the one of the workflows, and the start of a run.

use flow_api::{WorkflowSummary, Workflows as _};
use nsh_core::prelude::*;

use crate::act::Caller;
use crate::live;
use crate::store::{self, Feed};
use crate::theme::colour;

/// What `show` draws of the workflows that flow lists, below why the last read failed when it did, or what it waits for
/// before the first one. What flow lists is no part of the stream: it is read as the page opens while the stream is
/// live, and again each time the stream is live again, so that a failure goes with the cut that caused it. No other
/// change of the store reads it.
pub(crate) fn listed<V: IntoElement>(show: impl Fn(Vec<WorkflowSummary>) -> V + 'static) -> View {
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

    view()
        // nsh keeps the last list after a failure: why the last read failed shows above it.
        .child(dynamic(move || {
            listed.error().map(|why| {
                text(format!("The workflows could not be read: {why}"))
                    .text_color(colour(|theme| theme.attention))
            })
        }))
        .child(dynamic(move || match listed.get() {
            Some(workflows) => Some(show(workflows).into_element()),
            None if listed.error().is_some() => None,
            None => Some(
                text(match listed.loading() {
                    true => "Reading the workflows…",
                    false => "The workflows are read once the stream is live.",
                })
                .text_color(colour(|theme| theme.quiet))
                .into_element(),
            ),
        }))
}
