//! The token that a page sends to flow, and why flow refused the last one. It is kept in the app's storage, nsh's, under
//! `token`: on the web, the browser's `localStorage`, under the prefix of the app's id; on a desktop, the app's
//! `storage.json`, in its data folder. Its signal is apart from the store, which holds what flow gives.

use nsh_core::prelude::*;
use nsh_core::storage::Storage;

/// The key of the token in the storage.
const KEY: &str = "token";

/// The token given, and why the last one was refused, as the page says it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept {
    token: Option<String>,
    refused: Option<String>,
}

/// A surface starts with the token that its storage keeps.
impl Default for Kept {
    fn default() -> Self {
        Self {
            token: Storage::get_item(KEY),
            refused: None,
        }
    }
}

fn kept() -> Signal<Kept> {
    global::<Kept>()
}

/// The token given, none before one is, nor once flow has refused it.
pub(crate) fn given() -> Option<String> {
    kept().with(|kept| kept.token.clone())
}

/// Why the last token was refused, until another one is given.
pub(crate) fn refusal() -> Option<String> {
    kept().with(|kept| kept.refused.clone())
}

/// Gives `token`, and keeps it for the next time the UI opens. A blank one is not a token, and one that is not written
/// as a token is refused here: the client would not send it.
pub(crate) fn give(token: &str) {
    let token = token.trim();

    if token.is_empty() {
        return;
    }

    if !is_written_as_a_token(token) {
        return kept().set(Kept {
            token: None,
            refused: Some(
                "This is not a token: a token is letters, digits, `-._~+/`, and `=` at its end."
                    .to_owned(),
            ),
        });
    }

    // The token still works until the page closes: the UI asks for it again only then.
    if let Err(full) = Storage::set_item(KEY, token) {
        log::warn!("the token is not kept for the next time: {full}");
    }

    kept().set(Kept {
        token: Some(token.to_owned()),
        refused: None,
    });
}

/// Forgets the token, as the user asks: the UI asks for it again.
pub(crate) fn forget() {
    Storage::remove_item(KEY);
    kept().set(Kept {
        token: None,
        refused: None,
    });
}

/// Forgets the token, which flow refused for `why`: the UI asks for another one.
pub(crate) fn refused(why: &str) {
    Storage::remove_item(KEY);
    kept().set(Kept {
        token: None,
        refused: Some(format!("flow refused the token: {why}")),
    });
}

/// Whether `token` is a `b64token` of RFC 6750, which a bearer token is: letters, digits and `-._~+/`, then `=` alone.
fn is_written_as_a_token(token: &str) -> bool {
    let body = token.trim_end_matches('=');

    !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._~+/".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_written_as_rfc_6750_says() {
        for token in ["mF_9.B5f-4.1JqM", "a+b/c~d==", "A1"] {
            assert!(is_written_as_a_token(token), "{token}");
        }

        for token in ["not the token", "==", "a=b", "café", "a,b"] {
            assert!(!is_written_as_a_token(token), "{token}");
        }
    }
}
