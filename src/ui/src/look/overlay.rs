//! What is modal: the ground that dims the window, and the card over it.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/overlay.ts`.

use nsh_core::prelude::*;

use super::surface::{floating, panel};
use crate::theme::colour;

/// How much of the ground that dims the window hides it.
const SCRIM: f32 = 0.7;

/// The space that a card leaves above and below it, beside what the device takes.
const AROUND: f32 = 12.0;

/// The ground between the window and what is modal, as large as the window, made of `well`, with `card` in its middle.
pub(crate) fn scrim(card: View) -> View {
    view()
        .test_id("scrim")
        .flex_1()
        .items_center()
        .justify_center()
        .pt_safe_area_plus(px(AROUND))
        .pb_safe_area_plus(px(AROUND))
        .bg(colour(|theme| theme.well).opacity(SCRIM))
        .child(card)
}

/// A card over a [`scrim`]: a panel `width` wide, and 90 % of the window at most. It is never higher than the window:
/// what scrolls in it gives up its height first.
pub(crate) fn card(width: f32) -> View {
    floating(panel())
        .flex_shrink(1.0)
        .min_h(px(0.0))
        .w(px(width))
        .max_w(relative(0.9))
        .p(px(20.0))
        .rounded(px(16.0))
}
