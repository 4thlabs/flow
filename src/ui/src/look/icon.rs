//! The icons, each a line along a path.
//!
//! The paths of this file are modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in
//! `nsh-LICENSE-APACHE`: `examples/nsh-gallery-ui/icons.tsx`.

use nsh_core::element::{ImageSrc, Svg};
use nsh_core::prelude::*;

/// What opens a list below it.
pub(super) const DOWN: &str = "M4.5 6.75 9 11.25 13.5 6.75";

/// What is chosen.
pub(super) const CHOSEN: &str = "M4 9.5 7.6 12.6 14 5.4";

/// One less.
pub(super) const LESS: &str = "M3.6 9H14.4";

/// One more.
pub(super) const MORE: &str = "M9 3.6V14.4M3.6 9H14.4";

/// The whole of a drawing: the corners around it.
pub(super) const WHOLE: &str = "M3.5 6.75V5A1.5 1.5 0 0 1 5 3.5H6.75M11.25 3.5H13A1.5 1.5 0 0 1 14.5 5V6.75M14.5 11.25V13A1.5 1.5 0 0 1 13 14.5H11.25M6.75 14.5H5A1.5 1.5 0 0 1 3.5 13V11.25";

/// What closes a panel.
pub(super) const CLOSE: &str = "M5.25 5.25 12.75 12.75M12.75 5.25 5.25 12.75";

/// The panels of a page: one on top, and two below it.
pub(super) const PANELS: &str = "M4.75 3.25H13.25A1.5 1.5 0 0 1 14.75 4.75V13.25A1.5 1.5 0 0 1 13.25 14.75H4.75A1.5 1.5 0 0 1 3.25 13.25V4.75A1.5 1.5 0 0 1 4.75 3.25ZM3.25 7.75H14.75M9 7.75V14.75";

/// An icon, `side` points wide and high: a line along `path`, an SVG path in a box of 18 points, in the colour of its
/// text, `currentColor`. Screen readers do not hear it: the label beside it says what it is for.
pub(super) fn drawn(path: &str, side: f32) -> Svg {
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#
    );

    svg(ImageSrc::svg_markup(&markup))
        .accessibility_elements_hidden(true)
        .w(px(side))
        .h(px(side))
        .flex_shrink(0.0)
}
