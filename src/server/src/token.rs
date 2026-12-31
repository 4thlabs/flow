//! The token of flow, which the routes of the runs take: flow keeps only its hash, in the settings, and the user gives
//! the token to their session and to the UI.

use std::fmt;

use quoll::{Authenticate, Bearer, Error};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::{App, SettingsError};

/// Who calls a route that takes the token, once it is checked: the user, who is alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct User;

impl Authenticate<Bearer> for App {
    type Caller = User;

    async fn authenticate(&self, token: String) -> quoll::Result<User> {
        let Some(hash) = &self.token else {
            return Err(Error::unauthorized(send_the_token(false, None)));
        };

        match hash.admits(&token) {
            true => Ok(User),
            false => Err(Error::unauthorized(
                "this is not the token whose hash is in flow's settings: send the one that `flow token` printed, or \
                 make a new one with it",
            )),
        }
    }
}

/// What a caller with no token must do, with a hash in the settings or not: a session of the tools of the flow at
/// `mcp`, such as `127.0.0.1:4170`, sends it in its MCP settings. Any other caller, with no `mcp`, sends it in its
/// requests: on the second address of the UI, or when the address is not known.
pub(crate) fn send_the_token(has_hash: bool, mcp: Option<&str>) -> String {
    // flow names no program of a session: what to send, and where, are the same for any.
    let (what, send) = match mcp {
        Some(host) => (
            "tool",
            format!(
                "send it as `Authorization: Bearer <token>`, in the MCP settings of this session for the tools of \
                 flow, at `http://{host}/mcp`"
            ),
        ),
        None => (
            "route",
            "send it as `Authorization: Bearer <token>`".to_owned(),
        ),
    };

    match has_hash {
        true => format!(
            "this {what} takes flow's token: {send}, with the token that `flow token` printed"
        ),
        false => format!(
            "flow has no token yet: run `flow token`, put the line `token_hash = ...` that it prints at the root of \
             flow's settings, restart flow, then {send}, with the token that `flow token` printed"
        ),
    }
}

/// The SHA-256 of the token of flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct TokenHash([u8; 32]);

impl TokenHash {
    /// The hash of `token`.
    pub fn of(token: &str) -> Self {
        Self(Sha256::digest(token.as_bytes()).into())
    }

    /// Whether `token` is the one of this hash, compared in a time that does not tell how much of it is right.
    pub fn admits(&self, token: &str) -> bool {
        Self::of(token).0.ct_eq(&self.0).into()
    }
}

/// Makes a token, of 32 random bytes in hex, and gives it with its hash.
///
/// # Errors
///
/// When the system gives no random bytes.
pub(crate) fn token() -> Result<(String, TokenHash), getrandom::Error> {
    let mut bytes = [0; 32];

    getrandom::fill(&mut bytes)?;

    let token = hex(&bytes);
    let hash = TokenHash::of(&token);

    Ok((token, hash))
}

/// Makes the token of the routes of the runs, and prints it with the line of the settings that holds its hash. It writes
/// no file: flow keeps the token nowhere.
///
/// # Errors
///
/// When the system gives no random bytes.
pub fn print_token() -> Result<(), getrandom::Error> {
    let (token, hash) = token()?;

    println!("The token, which flow keeps nowhere: give it to your session and to the UI.");
    println!("  {token}");
    println!("The line of the settings, at their root:");
    println!("  token_hash = \"{hash}\"");
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl fmt::Display for TokenHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&hex(&self.0))
    }
}

impl TryFrom<String> for TokenHash {
    type Error = SettingsError;

    fn try_from(text: String) -> Result<Self, SettingsError> {
        let wrong = || {
            SettingsError::new(
                "`token_hash` is the SHA-256 of the token, in 64 hex digits: `flow token` gives one",
            )
        };
        let digits = text.as_bytes();

        if digits.len() != 64 || !digits.iter().all(u8::is_ascii_hexdigit) {
            return Err(wrong());
        }

        let mut hash = [0; 32];

        for (byte, pair) in hash.iter_mut().zip(digits.chunks(2)) {
            let pair = std::str::from_utf8(pair).map_err(|_| wrong())?;

            *byte = u8::from_str_radix(pair, 16).map_err(|_| wrong())?;
        }

        Ok(Self(hash))
    }
}

#[cfg(test)]
mod tests {
    use super::{TokenHash, token};

    #[test]
    fn a_token_is_admitted_by_its_hash_only() {
        let (made, hash) = token().expect("random bytes");
        let read = TokenHash::try_from(hash.to_string()).expect("its hex is read");

        assert_eq!(made.len(), 64);
        assert_eq!(read, hash);
        assert!(hash.admits(&made));
        assert!(!hash.admits(&made[1..]));
        assert!(!hash.admits(""));
        assert_ne!(token().expect("random bytes").0, made);

        // The hash of `abc`, from its standard.
        assert_eq!(
            TokenHash::of("abc").to_string(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        for wrong in ["", "ab", &"g".repeat(64), &"é".repeat(32), &"a".repeat(65)] {
            assert!(TokenHash::try_from(wrong.to_owned()).is_err(), "{wrong}");
        }
    }
}
