//! The end of the open run, at the right of its heading: Stop for a run that goes on, Clean for one that is over. Each
//! asks once more, in the platform's alert dialog, before it calls flow.

use std::future::Future;

use flow_api::{ApiClient, Runs as _};
use nsh_base::{AlertDialogOptions, alert_dialog};
use nsh_core::prelude::*;

use crate::act::{self, Caller, Sending};
use crate::look;
use crate::runs::{Group, cleaning};
use crate::store;

/// What ends the open run: Stop while it goes on, Clean once it is over, with what cleaning it removes, nothing while
/// flow has not shown it. It shows afresh only for another run, or when the run goes from Stop to Clean: any other
/// change of the run keeps an action on its way.
pub(crate) fn end() -> impl IntoElement {
    let shown = computed(|| {
        let detail = store::open_detail()?;
        let over = Group::of(&detail.run.status) == Group::Arrived;
        let removes = over.then(|| cleaning(&detail));

        Some((detail.run.name, removes))
    });

    dynamic(move || {
        shown.get().map(|(name, removes)| {
            untracked(move || match removes {
                Some(removes) => clean(name, removes).into_element(),
                None => stop(name).into_element(),
            })
        })
    })
}

/// Stop, which says first that the run `name` and its agents stop for good, and what stays.
fn stop(name: String) -> impl IntoElement {
    let asked = alert_dialog()
        .title(format!("Stop {name} for good?"))
        .description(
            "The run and its agents stop for good: it cannot go on. Its branch, its worktree and its pull request \
             stay.",
        )
        .cancel("keep", "Keep it going")
        .destructive("stop", "Stop it for good");

    asks(
        (asked, "stop"),
        ["Stop", "Stopping…", "Asked to stop"],
        move |api: ApiClient| {
            let name = name.clone();

            async move { api.runs().stop(name).await.map(|_| Sending::Sent) }
        },
    )
}

/// Clean, which says first what cleaning the run `name` `removes`.
fn clean(name: String, removes: String) -> impl IntoElement {
    let asked = alert_dialog()
        .title(format!("Clean {name}?"))
        .description(removes)
        .cancel("keep", "Keep it")
        .destructive("clean", "Clean it");

    asks(
        (asked, "clean"),
        ["Clean", "Cleaning…", "Asked to clean"],
        move |api: ApiClient| {
            let name = name.clone();

            async move { api.runs().clean(name).await.map(|_| Sending::Sent) }
        },
    )
}

/// The button that asks `asked`, then calls flow with `call` once the user chooses its action. It says `said`: before
/// the call, while it is on its way, and once flow has taken it.
fn asks<F>(
    asked: (AlertDialogOptions, &'static str),
    said: [&'static str; 3],
    call: impl Fn(ApiClient) -> F + Clone + 'static,
) -> impl IntoElement
where
    F: Future<Output = Result<Sending, quoll::Error>> + 'static,
{
    let caller = use_context::<Caller>();
    let sending = signal(Sending::Not);
    let closed = act::closed(sending);
    let press = {
        let closed = closed.clone();

        move || {
            let Some(caller) = caller.as_ref() else {
                return;
            };

            if !untracked(&closed) {
                caller.call(sending, Some(asked.clone()), call.clone());
            }
        }
    };
    let [before, going, sent] = said;

    look::quiet(move || match sending.get() {
        Sending::Not => before,
        Sending::Going => going,
        Sending::Sent => sent,
    })
    .disabled(closed)
    .on_press(move |_: &()| press())
}

#[cfg(test)]
mod tests;
