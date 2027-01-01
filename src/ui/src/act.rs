//! What the parts call flow with, beside the stream: the client, which the root provides once flow has answered.

use std::fmt;

use flow_api::ApiClient;

/// What a part calls flow with: the client. The root provides it: a part takes it with `use_context::<Caller>()`, none
/// before flow has answered.
#[derive(Clone)]
pub(crate) struct Caller {
    api: ApiClient,
}

impl fmt::Debug for Caller {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Caller").finish_non_exhaustive()
    }
}

impl Caller {
    /// The caller of `api`.
    pub(crate) fn here(api: ApiClient) -> Self {
        Self { api }
    }

    /// The client, for what a part reads of flow beside the stream, such as the workflows.
    pub(crate) fn api(&self) -> &ApiClient {
        &self.api
    }
}
