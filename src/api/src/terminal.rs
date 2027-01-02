//! The terminals of flow: what each one is, what opens one, and what it prints.

use std::fmt;
use std::num::NonZeroU16;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use schemars::JsonSchema;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A terminal of flow, with the shell of the user in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Terminal {
    /// Its id, a UUID: no other terminal has it, not even after flow restarts.
    pub id: String,
    /// The folder where its program started.
    pub folder: String,
    /// The run in whose worktree it was opened, when it was opened by one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Its size.
    pub size: TerminalSize,
    /// How many bytes its program has printed. A client that comes reads it, then follows the output: what is before
    /// this place was printed before it came. Its emulator answers no question that a program asked there, as one that
    /// has ended may have, and the answer would be typed in the shell.
    pub printed: u64,
    /// How its program ended, once it has. Its output is still there, until the terminal is closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<TerminalEnd>,
}

/// A terminal to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewTerminal {
    /// Where its shell starts.
    pub start_in: StartIn,
    /// Its size.
    pub size: TerminalSize,
}

/// Where the shell of a terminal starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartIn {
    /// In the worktree of this run.
    Run(String),
    /// In this folder: its absolute path, on the machine of flow.
    Folder(String),
}

/// The size of a terminal, in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TerminalSize {
    /// How many cells a line has.
    pub columns: NonZeroU16,
    /// How many lines it has.
    pub rows: NonZeroU16,
}

/// How the program of a terminal ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TerminalEnd {
    /// On its own, with this code.
    Code(i32),
    /// By this signal.
    Signal(i32),
    /// The system did not let flow wait for it, or kill it: flow no longer holds it.
    Lost,
}

/// What a terminal that is followed tells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TerminalEvent {
    /// Its program printed.
    Output {
        /// The place of the first of the bytes: how many were printed before it. What comes next is at this place plus
        /// the number of the bytes, unless an event `skipped` comes before.
        place: u64,
        /// What it printed, 64 KiB at most, in base64. It may cut a character, or an escape sequence.
        bytes: TerminalBytes,
    },
    /// What comes next is no longer kept: the client resets its screen, writes `restore` in it, then goes on with the
    /// events that follow.
    Skipped {
        /// The place of the first byte kept, where the next event begins.
        place: u64,
        /// What puts back the modes that the bytes before `place` left, such as the other screen, the mouse or the paste
        /// between brackets, then the start of the escape sequence that `place` cuts, if any. In base64, and it counts in
        /// no place. What the screen showed is not in it.
        restore: TerminalBytes,
    },
    /// Its program ended, and all that it printed was given: the last event.
    End {
        /// How it ended.
        end: TerminalEnd,
    },
}

/// What a program printed. It is in base64 in JSON, which holds no bytes, and a `Debug` shows how many there are only.
#[derive(Clone, PartialEq, Eq)]
pub struct TerminalBytes(pub Vec<u8>);

impl fmt::Debug for TerminalBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TerminalBytes({} bytes)", self.0.len())
    }
}

impl Serialize for TerminalBytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for TerminalBytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;

        // Its own error would show a byte of the text.
        let bytes = STANDARD.decode(text);

        bytes
            .map(Self)
            .map_err(|_| D::Error::custom("the bytes of a terminal are not in base64"))
    }
}

impl JsonSchema for TerminalBytes {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "TerminalBytes".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "contentEncoding": "base64" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_go_through_json_and_are_in_no_debug() {
        let event = TerminalEvent::Output {
            place: 7,
            bytes: TerminalBytes(b"\x1b[1mhello\xff".to_vec()),
        };
        let json = serde_json::to_string(&event).expect("it is JSON");

        assert_eq!(
            json,
            r#"{"kind":"output","place":7,"bytes":"G1sxbWhlbGxv/w=="}"#
        );
        assert_eq!(
            serde_json::from_str::<TerminalEvent>(&json).expect("it reads"),
            event
        );
        assert_eq!(
            format!("{event:?}"),
            "Output { place: 7, bytes: TerminalBytes(10 bytes) }"
        );

        let wrong = serde_json::from_str::<TerminalBytes>("\"a!\"").expect_err("no base64");

        assert!(!wrong.to_string().contains("33"), "{wrong}");
    }

    #[test]
    fn a_skip_goes_through_json_and_its_bytes_are_in_no_debug() {
        let event = TerminalEvent::Skipped {
            place: 7,
            restore: TerminalBytes(b"\x1b[?25l".to_vec()),
        };
        let json = serde_json::to_string(&event).expect("it is JSON");

        assert_eq!(json, r#"{"kind":"skipped","place":7,"restore":"G1s/MjVs"}"#);
        assert_eq!(
            serde_json::from_str::<TerminalEvent>(&json).expect("it reads"),
            event
        );
        assert_eq!(
            format!("{event:?}"),
            "Skipped { place: 7, restore: TerminalBytes(6 bytes) }"
        );
    }

    #[test]
    fn an_end_and_a_start_read_as_they_are_said() {
        let end = TerminalEvent::End {
            end: TerminalEnd::Code(3),
        };

        assert_eq!(
            serde_json::to_string(&end).expect("it is JSON"),
            r#"{"kind":"end","end":{"code":3}}"#
        );

        let new = r#"{"start_in":{"run":"flow-12"},"size":{"columns":80,"rows":24}}"#;
        let new: NewTerminal = serde_json::from_str(new).expect("it reads");

        assert_eq!(new.start_in, StartIn::Run("flow-12".to_owned()));

        let flat = r#"{"columns":0,"rows":24}"#;

        assert!(serde_json::from_str::<TerminalSize>(flat).is_err());
    }
}
