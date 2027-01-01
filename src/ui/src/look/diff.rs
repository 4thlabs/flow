//! The styles of nsh-base's `diff_view`.

use nsh_base::DiffViewStyles;
use nsh_base::text_view::PartStyle;
use nsh_core::EdgeInsets;
use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

use super::UNJOINED;
use crate::theme::colour;

/// The styles of the parts of nsh-base's `diff_view`, which draws them in its own colours otherwise: on `well`, its
/// text in `text`, its line numbers in `quiet`, the lines added on `added`, and the lines removed on `removed`.
pub(crate) fn diff() -> DiffViewStyles {
    let part = |style: StyleRefinement| Some(PartStyle(style.into()));
    let (well, text_ink, quiet) = (
        colour(|theme| theme.well),
        colour(|theme| theme.text),
        colour(|theme| theme.quiet),
    );
    let mut styles = DiffViewStyles::default();

    styles.side = part(
        StyleRefinement::default()
            .bg(well)
            .text_color(text_ink)
            .font_feature_settings(UNJOINED),
    );
    styles.gutter = part(StyleRefinement::default().bg(well));
    styles.line_number = part(StyleRefinement::default().text_color(quiet));
    styles.line_added = part(StyleRefinement::default().bg(colour(|theme| theme.added)));
    styles.line_deleted = part(StyleRefinement::default().bg(colour(|theme| theme.removed)));
    styles.indicator_added = part(StyleRefinement::default().text_color(text_ink));
    styles.indicator_deleted = part(StyleRefinement::default().text_color(text_ink));
    styles.separator = part(
        StyleRefinement::default()
            .bg(colour(|theme| theme.panel))
            .text_color(quiet)
            // It quotes a line of the file, outside of the side.
            .font_feature_settings(UNJOINED),
    );
    styles.line_selected = part(StyleRefinement::default().bg(colour(|theme| theme.selected)));
    styles
}

/// The space above the first line of a `diff_view`, and below its last one.
pub(crate) fn diff_inset() -> EdgeInsets {
    EdgeInsets {
        top: px(14.0),
        bottom: px(24.0),
        ..EdgeInsets::default()
    }
}

/// The head of a piece of a `diff_view` whose patch has several, which nsh draws in its own colours otherwise: `path`,
/// in `quiet`, on `panel`. It is in no side of the diff, so it takes [`UNJOINED`] itself.
pub(crate) fn diff_head(path: SharedString) -> Text {
    text(path)
        .px(px(12.0))
        .bg(colour(|theme| theme.panel))
        .text_color(colour(|theme| theme.quiet))
        .font_feature_settings(UNJOINED)
}
