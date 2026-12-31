//! The type of the UI, Overpass and Overpass Mono, in the binary. Both are under the SIL Open Font License, whose
//! text is in `fonts/OFL.txt`.

use nsh_core::element::{FONT_MONO, FONT_SANS};
use nsh_core::prelude::*;

/// Each font, beside the token of nsh that its family takes: the default text, then the monospaced one. Both are
/// variable fonts, which draw every weight.
const FONTS: [(&str, &[u8]); 2] = [
    (FONT_SANS, include_bytes!("../fonts/Overpass[wght].ttf")),
    (FONT_MONO, include_bytes!("../fonts/OverpassMono[wght].ttf")),
];

/// Registers the fonts, then draws the text with them: each token takes the family name that its font gives, and
/// the app's other tokens stay.
pub(crate) fn register() {
    spawn(async {
        let mut families = Vec::new();

        for (token, data) in FONTS {
            match register_font(data).await {
                Ok(family) => families.push((token, family)),
                // Text falls back to the platform's font, as nsh's own fonts do when they fail.
                Err(why) => log::error!("a font of flow is refused: {why}"),
            }
        }

        // Read after the fonts, with no wait before they are set: a change of the tokens meanwhile stays.
        let mut drawn = Tokens::clone(&untracked(tokens));

        for (token, family) in families {
            drawn.set_font(token, family);
        }

        set_tokens(drawn);
    });
}
