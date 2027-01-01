//! The type of the UI, Inter and Overpass Mono, in the binary. Both are under the SIL Open Font License, whose text is
//! in `fonts/Inter-LICENSE.txt` for the first, and in `fonts/OFL.txt` for the second.

use nsh_core::element::{FONT_MONO, FONT_SANS};
use nsh_core::prelude::*;

/// Each font, beside the token of nsh that its family takes: the default text, then the monospaced one. Both are
/// variable fonts, which draw every weight.
const FONTS: [(&str, &[u8]); 2] = [
    (FONT_SANS, include_bytes!("../fonts/InterVariable.ttf")),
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

#[cfg(test)]
mod tests {
    use std::ops::RangeInclusive;

    use skrifa::raw::tables::gpos::{MarkBasePos, MarkLigPos, MarkMarkPos, PositionSubtables};
    use skrifa::raw::tables::layout::CoverageTable;
    use skrifa::raw::{ReadError, TableProvider as _};
    use skrifa::{FontRef, GlyphId, MetadataProvider as _};

    use super::FONTS;

    /// The glyphs that the mark lookups of the font attach to the glyph before them.
    fn attached(font: &FontRef<'_>) -> Result<Vec<GlyphId>, ReadError> {
        let mut marks = Vec::new();

        for lookup in font.gpos()?.lookup_list()?.lookups().iter() {
            let coverages: Vec<Result<CoverageTable<'_>, ReadError>> = match lookup?.subtables()? {
                PositionSubtables::MarkToBase(all) => (all.iter())
                    .map(|one| match one? {
                        MarkBasePos::Format1(one) => one.mark_coverage(),
                        MarkBasePos::Format2(one) => one.mark_coverage(),
                    })
                    .collect(),
                PositionSubtables::MarkToLig(all) => (all.iter())
                    .map(|one| match one? {
                        MarkLigPos::Format1(one) => one.mark_coverage(),
                        MarkLigPos::Format2(one) => one.mark_coverage(),
                    })
                    .collect(),
                PositionSubtables::MarkToMark(all) => (all.iter())
                    .map(|one| match one? {
                        MarkMarkPos::Format1(one) => one.mark1_coverage(),
                        MarkMarkPos::Format2(one) => one.mark1_coverage(),
                    })
                    .collect(),
                _ => continue,
            };

            for coverage in coverages {
                marks.extend(coverage?.iter());
            }
        }

        Ok(marks)
    }

    /// The characters drawn over the letter before them: those that Unicode classes as marks with no width of their
    /// own, in the ranges that the fonts have, and the font's own, in the private use area.
    const COMBINING: [RangeInclusive<u32>; 7] = [
        0x300..=0x36f,
        0x483..=0x489,
        0x1dc0..=0x1dff,
        0x20d0..=0x20f0,
        0x2de0..=0x2dff,
        0xa69e..=0xa69f,
        0xe000..=0xf8ff,
    ];

    /// Whether `char` is drawn over the letter before it.
    fn combines(char: u32) -> bool {
        COMBINING.iter().any(|range| range.contains(&char))
    }

    /// A shaper such as HarfBuzz gives no width to a glyph that GDEF classes as a mark, and draws one of the marks of a
    /// mark lookup over the letter before it: a spacing character there would be drawn on a letter, as `` ` `` was.
    #[test]
    fn a_spacing_character_is_no_mark() -> Result<(), ReadError> {
        for (token, data) in FONTS {
            let font = FontRef::new(data)?;
            let classes = font
                .gdef()?
                .glyph_class_def()
                .ok_or(ReadError::NullOffset)??;
            let attached = attached(&font)?;
            let marks: Vec<String> = font
                .charmap()
                .mappings()
                .filter(|(char, _)| !combines(*char))
                .filter(|(_, glyph)| classes.get(*glyph) == 3 || attached.contains(glyph))
                .map(|(char, _)| format!("U+{char:04X}"))
                .collect();

            assert!(marks.is_empty(), "{token}: {marks:?}");
        }

        Ok(())
    }
}
