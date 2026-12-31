//! Where the UI calls flow: the client that a window was launched with, else the address it was built with, else the
//! origin of its page.

use std::sync::OnceLock;

use flow_api::{Api, ApiClient};
use nsh_core::prelude::app_url;
use quoll::client;
use url::Url;

/// The client that the program `flow` gives the UI before it opens the window: of the flow in its process, or of one
/// that runs elsewhere, with its token. A static, as nsh gives the root of a window no other way in:
/// [`App`](crate::App) takes no props but JSON values, a context would need the same global above the root, and the
/// options of a launch are JSON. `nsh run`, `nsh package` and the web make their own runner, which never sets it.
static LAUNCHED: OnceLock<ApiClient> = OnceLock::new();

/// Gives the UI `api`, the client it calls, with the token it sends, before the window that shows it opens. A window
/// launched so never asks for a token.
///
/// # Errors
///
/// When the UI has a client already: it is launched once.
pub fn launched_with(api: ApiClient) -> Result<(), String> {
    LAUNCHED
        .set(api)
        .map_err(|_| "the UI has a client already: `launched_with` is called once".into())
}

/// Whether the UI was launched with its client: it then has its token too.
pub(crate) fn launched() -> bool {
    LAUNCHED.get().is_some()
}

/// The client of flow: the one the UI was launched with, else one that sends `token` to the address the UI was built
/// with, else to the origin of its page.
pub(crate) async fn client(token: &str) -> Result<ApiClient, String> {
    if let Some(api) = LAUNCHED.get() {
        return Ok(api.clone());
    }

    let page = app_url().await;
    let address = address(option_env!("FLOW_URL"), page.as_deref())?;

    client::builder()
        .with(client::bearer(token))
        .build::<Api>(&address)
        .map_err(|error| error.to_string())
}

/// The address of a UI that `flow window` did not launch: `FLOW_URL` when the UI was built with it, as
/// `cargo quoll dev` builds it. Else the origin of the page that serves it. Else there is no flow to call: a UI that
/// `nsh run` runs natively without `FLOW_URL`.
fn address(built: Option<&str>, page: Option<&str>) -> Result<String, String> {
    if let Some(built) = built {
        return Ok(built.to_owned());
    }

    page.and_then(|page| Url::parse(page).ok())
        .filter(|page| matches!(page.scheme(), "http" | "https"))
        .map(|page| page.origin().ascii_serialization())
        .ok_or_else(|| {
            "no flow to call: build the UI with FLOW_URL, as FLOW_URL=http://127.0.0.1:4170".into()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_built_in_comes_first() {
        assert_eq!(
            address(
                Some("http://127.0.0.1:4172"),
                Some("http://127.0.0.1:8790/")
            ),
            Ok("http://127.0.0.1:4172".into())
        );
    }

    #[test]
    fn a_page_gives_its_origin() {
        assert_eq!(
            address(
                None,
                Some("https://flow.example.com:8443/ui/?run=flow-12#top")
            ),
            Ok("https://flow.example.com:8443".into())
        );
        assert_eq!(
            address(None, Some("http://127.0.0.1:4170/")),
            Ok("http://127.0.0.1:4170".into())
        );
    }

    #[test]
    fn no_page_and_no_address_is_an_error() {
        for page in [None, Some("flow://runs/flow-12"), Some("not a url")] {
            let error = address(None, page).unwrap_err();

            assert!(error.contains("FLOW_URL"), "{page:?}: {error}");
        }
    }
}
