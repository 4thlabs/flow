//! The theme: every colour that the window and the page are drawn with, each under its name. No component writes a
//! colour of its own. `attention` is an outline, a button, a station or a text, never the ground of a panel. What can be
//! worked out from the names, such as the halo of a station or the text on a button, is not a name.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A colour, written `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
pub struct Colour([u8; 3]);

impl Colour {
    /// Its red, green and blue, from 0 to 255, for what draws with it.
    #[must_use]
    pub fn rgb(self) -> [u8; 3] {
        self.0
    }
}

impl FromStr for Colour {
    type Err = ColourError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let refused = || ColourError(text.to_owned());

        let Some(digits) = text.strip_prefix('#') else {
            return Err(refused());
        };

        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(refused());
        }

        let channel = |at: usize| {
            u8::from_str_radix(&digits[at..at + 2], 16).expect("two hex digits, checked above")
        };

        Ok(Self([channel(0), channel(2), channel(4)]))
    }
}

impl TryFrom<String> for Colour {
    type Error = ColourError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Colour> for String {
    fn from(colour: Colour) -> Self {
        colour.to_string()
    }
}

impl fmt::Display for Colour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [red, green, blue] = self.0;

        write!(f, "#{red:02x}{green:02x}{blue:02x}")
    }
}

/// A text that is not a colour: it keeps the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColourError(pub String);

impl fmt::Display for ColourError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a colour, written `#rrggbb`", self.0)
    }
}

impl Error for ColourError {}

/// The colours of the window and of the page, each under its name. A name left out takes the colour of flow's theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    /// Behind everything.
    pub ground: Colour,
    /// The terminal and the changes.
    pub well: Colour,
    /// A card, a question.
    pub panel: Colour,
    /// The run that is open.
    pub selected: Colour,
    /// What separates two parts.
    pub line: Colour,
    /// The edge of a field, and the ring of an option.
    pub edge: Colour,
    /// The text, and a station.
    pub text: Colour,
    /// The second text.
    pub quiet: Colour,
    /// The lines of the map.
    pub track: Colour,
    /// What works.
    pub working: Colour,
    /// What waits for the user: an outline, a button, a station or a text, never the ground of a panel.
    pub attention: Colour,
    /// A line that a change adds.
    pub added: Colour,
    /// A line that a change removes.
    pub removed: Colour,
}

impl Default for Theme {
    /// The theme of flow.
    fn default() -> Self {
        Self {
            ground: Colour([0x17, 0x18, 0x1b]),
            well: Colour([0x10, 0x11, 0x13]),
            panel: Colour([0x1f, 0x20, 0x24]),
            selected: Colour([0x33, 0x35, 0x3b]),
            line: Colour([0x33, 0x35, 0x3b]),
            edge: Colour([0x5b, 0x5e, 0x68]),
            text: Colour([0xf4, 0xf2, 0xee]),
            quiet: Colour([0xb9, 0xba, 0xc0]),
            track: Colour([0x4c, 0x4f, 0x59]),
            working: Colour([0x86, 0xc8, 0xff]),
            attention: Colour([0xff, 0x7a, 0x5c]),
            added: Colour([0x17, 0x32, 0x4a]),
            removed: Colour([0x46, 0x21, 0x1a]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The relative luminance of WCAG 2.
    fn luminance(colour: Colour) -> f64 {
        let linear = |channel: u8| {
            let value = f64::from(channel) / 255.0;

            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        let [red, green, blue] = colour.0;

        0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
    }

    /// The contrast ratio of WCAG 2, from 1 to 21.
    fn contrast(one: Colour, other: Colour) -> f64 {
        let (one, other) = (luminance(one), luminance(other));

        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    #[test]
    fn a_colour_is_read_and_written_as_rrggbb() {
        let colour: Colour = "#17181B".parse().expect("a colour");

        assert_eq!(colour, Colour([0x17, 0x18, 0x1b]));
        assert_eq!(colour.to_string(), "#17181b");
    }

    #[test]
    fn a_text_that_is_not_rrggbb_is_refused_with_it() {
        for text in ["#abc", "17181b", "#12345g", "#1234567", "#éé1234"] {
            assert_eq!(text.parse::<Colour>(), Err(ColourError(text.to_owned())));
            assert!(ColourError(text.to_owned()).to_string().contains(text));
        }
    }

    #[test]
    fn a_colour_in_json_is_checked_as_it_enters() {
        let theme: Theme = serde_json::from_str(r##"{"text": "#ffffff"}"##).expect("a theme");

        assert_eq!(theme.text, Colour([0xff, 0xff, 0xff]));
        assert_eq!(theme.ground, Theme::default().ground);
        assert!(serde_json::from_str::<Theme>(r#"{"text": "white"}"#).is_err());
    }

    #[test]
    fn every_text_of_flow_reaches_a_contrast_of_4_5() {
        let theme = Theme::default();
        let texts = [
            ("text", theme.text),
            ("quiet", theme.quiet),
            ("working", theme.working),
            ("attention", theme.attention),
        ];
        let grounds = [
            ("ground", theme.ground),
            ("well", theme.well),
            ("panel", theme.panel),
            ("selected", theme.selected),
            ("added", theme.added),
            ("removed", theme.removed),
        ];

        for (text, colour) in texts {
            for (ground, behind) in grounds {
                let ratio = contrast(colour, behind);

                assert!(ratio >= 4.5, "{text} on {ground}: {ratio:.2}");
            }
        }
    }
}
