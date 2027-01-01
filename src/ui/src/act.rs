//! What the parts call flow with, beside the stream: the client, which the root provides once flow has answered, and
//! the calls of the user's actions. Each runs under the owner of the connected shell, with the alert dialog that asks
//! first, if any, so that it outlives the part that made it. A refused token asks for another one, and any other
//! refusal is a toast, as flow says it. What flow answers changes nothing that is shown: the stream does.

use std::fmt;
use std::future::Future;

use flow_api::ApiClient;
use nsh_base::AlertDialogOptions;
use nsh_core::prelude::*;

use crate::components::refused;
use crate::live;
use crate::store::{self, Feed};

/// Where the call of an action is: the view's own, until the stream moves the run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Sending {
    /// Not sent yet, or refused.
    #[default]
    Not,
    /// On its way to flow.
    Going,
    /// flow took it.
    Sent,
}

/// What a part calls flow with: the client, and the owner of the shell that the root shows once flow has answered,
/// which its calls run under. The root provides it: a part takes it with `use_context::<Caller>()`, none before flow
/// has answered.
#[derive(Clone)]
pub(crate) struct Caller {
    api: ApiClient,
    owner: Owner,
}

impl fmt::Debug for Caller {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Caller").finish_non_exhaustive()
    }
}

impl Caller {
    /// The caller of `api`, whose calls run under the owner of what runs now.
    pub(crate) fn here(api: ApiClient) -> Self {
        Self {
            api,
            owner: Owner::current(),
        }
    }

    /// The client, for what a part reads of flow beside the stream, such as the workflows.
    pub(crate) fn api(&self) -> &ApiClient {
        &self.api
    }

    /// Calls flow with `call`, once the user chooses the action `yes` of `asked`, when the call asks first: `sending`
    /// follows it, `Going` from the press, then where `call` says that the action is once flow has answered, or `Not`
    /// again when flow refuses, or when the user does not choose `yes`. A refusal is said; an answer changes nothing
    /// here, as the stream brings what it did. Nothing while a call is on its way already, nor when the stream was lost
    /// while the user chose, which a toast says. What waits for the user outlives the part too.
    pub(crate) fn call<F>(
        &self,
        sending: Signal<Sending>,
        asked: Option<(AlertDialogOptions, &'static str)>,
        call: impl FnOnce(ApiClient) -> F + 'static,
    ) where
        F: Future<Output = Result<Sending, quoll::Error>> + 'static,
    {
        if sending.get_untracked() == Sending::Going {
            return;
        }

        let api = self.api.clone();

        // Going at once, before the dialog and the task: a second press that comes first finds it on its way.
        sending.set(Sending::Going);
        self.owner.run(move || {
            spawn(async move {
                if let Some((asked, yes)) = asked {
                    let chosen = match asked.show().await {
                        Ok(answer) => answer.action.as_deref() == Some(yes),
                        Err(why) => {
                            log::error!("the dialog did not show: {why}");
                            false
                        }
                    };

                    let is_cut = store::feed() != Feed::Live;

                    if chosen && is_cut {
                        refused("Nothing was sent: the stream of flow is not live.".to_owned());
                    }

                    // The part may be gone: what it shows goes with it.
                    if !chosen || is_cut {
                        sending.try_set(Sending::Not);
                        return;
                    }
                }

                let now = call(api).await.unwrap_or_else(|error| {
                    live::refusal(&error);
                    Sending::Not
                });

                sending.try_set(now);
            })
        });
    }
}

/// Whether an action that `sending` follows takes no press: with no client, while the stream is not live, and once it
/// is sent, until the stream moves the run.
pub(crate) fn closed(sending: Signal<Sending>) -> impl Fn() -> bool + Clone + 'static {
    let has_caller = use_context::<Caller>().is_some();

    move || !has_caller || store::feed() != Feed::Live || sending.get() != Sending::Not
}
