//! What the parts call flow with, beside the stream: the client, which the root provides once flow has answered, and
//! the calls of the user's actions. Each runs under the owner of the connected shell, as the dialog that asks first, if
//! any, so that it outlives the part that made it. A refused token asks for another one, and any other refusal is a
//! toast, as flow says it. What flow answers changes nothing that is shown, but the count of runs at once: the stream
//! does.

use std::fmt;
use std::future::Future;
use std::rc::Rc;

use flow_api::ApiClient;
use nsh_core::prelude::*;

use crate::components::{Asked, Words, refused};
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

/// What a part calls flow with: the client, the owner of the shell that the root shows once flow has answered, which its
/// calls run under, and what that shell asks once more. The root provides it: a part takes it with
/// `use_context::<Caller>()`, none before flow has answered.
#[derive(Clone)]
pub(crate) struct Caller {
    api: ApiClient,
    owner: Owner,
    asked: Signal<Option<Asked>>,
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
            asked: signal(None),
        }
    }

    /// The client, for what a part reads of flow beside the stream, such as the workflows.
    pub(crate) fn api(&self) -> &ApiClient {
        &self.api
    }

    /// What is asked once more, which the shell shows.
    pub(crate) fn asked(&self) -> Signal<Option<Asked>> {
        self.asked
    }

    /// Calls flow with `call`: `sending` follows it, `Going` from the press, then where `call` says that the action is
    /// once flow has answered, or `Not` again when flow refuses, which is said. Nothing while a call is on its way
    /// already.
    pub(crate) fn call<F>(
        &self,
        sending: Signal<Sending>,
        call: impl FnOnce(ApiClient) -> F + 'static,
    ) where
        F: Future<Output = Result<Sending, quoll::Error>> + 'static,
    {
        // The part may be gone, and its signal with it: what it asked is called all the same.
        if untracked(|| sending.try_get()) == Some(Sending::Going) {
            return;
        }

        let api = self.api.clone();

        // Going at once, before the task: a second press that comes first finds it on its way.
        sending.try_set(Sending::Going);
        self.owner.run(move || {
            spawn(async move {
                let now = call(api).await.unwrap_or_else(|error| {
                    live::refusal(&error);
                    Sending::Not
                });

                sending.try_set(now);
            })
        });
    }

    /// Asks `words` once more, then [`call`](Self::call)s flow with `call`, which `sending` follows, if the user chooses
    /// the action. Nothing when the stream was lost while they chose, which a toast says, nor while something is asked
    /// already. What waits for the user outlives the part too.
    pub(crate) fn ask<F>(
        &self,
        sending: Signal<Sending>,
        words: Words,
        call: impl Fn(ApiClient) -> F + Clone + 'static,
    ) where
        F: Future<Output = Result<Sending, quoll::Error>> + 'static,
    {
        if self.asked.with_untracked(Option::is_some) {
            return;
        }

        let caller = self.clone();
        let answer = move |is_chosen: bool| {
            // A dialog that goes away may still take a press: the first answer is the one.
            if caller.asked.with_untracked(Option::is_none) {
                return;
            }

            caller.asked.set(None);

            if !is_chosen {
                return;
            }

            if untracked(store::feed) != Feed::Live {
                refused("Nothing was sent: the stream of flow is not live.".to_owned());
                return;
            }

            caller.call(sending, call.clone());
        };

        self.asked.set(Some(Asked {
            words,
            answer: Rc::new(answer),
        }));
    }
}

/// Whether an action that `sending` follows takes no press: with no client, while the stream is not live, and once it
/// is sent, until the stream moves the run.
pub(crate) fn closed(sending: Signal<Sending>) -> impl Fn() -> bool + Clone + 'static {
    let has_caller = use_context::<Caller>().is_some();

    move || !has_caller || store::feed() != Feed::Live || sending.get() != Sending::Not
}
