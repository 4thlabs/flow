//! What the parts call flow with, beside the stream: the client, which the root provides once flow has answered, and
//! the calls of the user's actions. Each runs under the owner of the connected shell, so that it outlives the part that
//! made it. A refused token asks for another one, and any other refusal is a toast, as flow says it. What flow answers
//! changes nothing that is shown: the stream does.

use std::fmt;
use std::future::Future;

use flow_api::ApiClient;
use nsh_core::prelude::*;

use crate::live;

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

    /// Calls flow with `call`. A refusal is said; an answer changes nothing here, as the stream brings what it did.
    pub(crate) fn call<T, F>(&self, call: impl FnOnce(ApiClient) -> F + 'static)
    where
        T: 'static,
        F: Future<Output = Result<T, quoll::Error>> + 'static,
    {
        let api = self.api.clone();

        self.owner.run(move || {
            spawn(async move {
                if let Err(error) = call(api).await {
                    live::refusal(&error);
                }
            })
        });
    }
}
