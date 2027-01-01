//! What the controls are made of, each worked out from the colours of the theme: the glass of a button, the veil under
//! the pointer, the ring of the keyboard and the shadow of a list that opens.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/theme.ts`, `finishes.json`, `popup.tsx` and `look/press.ts`.

use flow_api::{Colour, Theme};
use nsh_core::prelude::*;

use crate::theme::colour;

/// How much of itself a control shows while it takes no press.
pub(super) const DIMMED: f32 = 0.5;

/// How much of itself a row shows while it is pressed.
pub(super) const PRESSED: f32 = 0.7;

/// A lit surface: a shade from its top to its bottom, in an edge, with a light along its top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Glass {
    top: AdaptiveColor,
    bottom: AdaptiveColor,
    edge: AdaptiveColor,
    light: AdaptiveColor,
}

impl Glass {
    /// `style` made of it. Its border is the caller's.
    pub(super) fn on<S: Styled>(self, style: S) -> S {
        style
            .bg_linear_to_b()
            .gradient_from(self.top)
            .gradient_to(self.bottom)
            .border_color(self.edge)
            .shadow([BoxShadow {
                offset_x: px(0.0),
                offset_y: px(1.0),
                blur: px(0.0),
                spread: px(0.0),
                color: self.light.dark.into(),
                inset: true,
            }])
    }
}

/// The glass of a button, in each of its states.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Finish {
    /// When nothing touches it.
    pub(super) rest: Glass,
    /// Under the pointer.
    pub(super) hover: Glass,
    /// While it is pressed.
    pub(super) pressed: Glass,
}

/// Whether the texts of the theme are light, on a dark ground. What lights a control is the lightest of its colours, and
/// what shades it the darkest: the texts are the first here, and the second in a theme that is light.
fn is_dark(theme: &Theme) -> bool {
    let light = |colour: Colour| {
        let [red, green, blue] = colour.rgb().map(u32::from);

        red * 3 + green * 6 + blue
    };

    light(theme.text) > light(theme.ground)
}

/// The lightest colour of the theme.
fn light(theme: &Theme) -> Colour {
    if is_dark(theme) {
        theme.text
    } else {
        theme.ground
    }
}

/// The darkest colour of the theme.
fn dark(theme: &Theme) -> Colour {
    if is_dark(theme) {
        theme.well
    } else {
        theme.text
    }
}

/// The glass of a button that is not the main one: the ground, with a little of the text, and lighter at its top.
pub(super) fn clear() -> Finish {
    let is_dark = is_dark(&use_context::<Theme>().expect("the root provides the theme"));
    let glass = |more, less, edge, lit| {
        let (top, bottom) = if is_dark { (more, less) } else { (less, more) };

        Glass {
            top: mixed(|theme| theme.text, |theme| theme.ground, top),
            bottom: mixed(|theme| theme.text, |theme| theme.ground, bottom),
            edge: veil(edge),
            light: colour(light).opacity(lit),
        }
    };

    Finish {
        rest: glass(0.10, 0.05, 0.15, 0.09),
        hover: glass(0.13, 0.09, 0.20, 0.10),
        pressed: glass(0.05, 0.05, 0.15, 0.0),
    }
}

/// The glass of the main button, made of the colour that `fill` gives: lighter at its top, darker at its bottom.
pub(super) fn lit(fill: fn(&Theme) -> Colour) -> Finish {
    let lighter = |share| mixed(light, fill, share);
    let darker = |share| mixed(dark, fill, share);
    let edge = darker(0.20);

    Finish {
        rest: Glass {
            top: lighter(0.22),
            bottom: darker(0.06),
            edge,
            light: colour(light).opacity(0.5),
        },
        hover: Glass {
            top: lighter(0.34),
            bottom: colour(fill),
            edge,
            light: colour(light).opacity(0.5),
        },
        pressed: Glass {
            top: darker(0.12),
            bottom: darker(0.18),
            edge,
            light: colour(light).opacity(0.16),
        },
    }
}

/// The colour that `over` gives mixed into the one that `under` gives: `share` of it, from 0 to 1.
fn mixed(over: fn(&Theme) -> Colour, under: fn(&Theme) -> Colour, share: f32) -> AdaptiveColor {
    colour(over)
        .dark
        .mix_oklab(colour(under).dark, share)
        .into()
}

/// A veil of the text over what is behind it, `share` of it, from 0 to 1.
pub(super) fn veil(share: f32) -> AdaptiveColor {
    colour(|theme| theme.text).opacity(share)
}

/// The colour of what the pointer is on: `chosen` while it `is_chosen`, as nsh ranks the style of the pointer over the
/// one of what is selected or checked, else `hover`.
pub(super) fn pointed(
    is_chosen: impl Fn() -> bool + 'static,
    chosen: AdaptiveColor,
    hover: AdaptiveColor,
) -> impl Fn() -> AdaptiveColor + 'static {
    move || if is_chosen() { chosen } else { hover }
}

/// The ring of what the keyboard is on, `offset` points out of its edge, which takes the same colour.
pub(super) fn ring<S: Styled>(style: S, offset: f32) -> S {
    ringed(style, offset, |theme| theme.working)
}

/// The [`ring`] in the colour that `edge` gives its edge, such as `text` on a ground of `working`, where an edge of
/// `working` would not show.
pub(super) fn ringed<S: Styled>(style: S, offset: f32, edge: fn(&Theme) -> Colour) -> S {
    let working = colour(|theme| theme.working);

    style
        .border_color(colour(edge))
        .outline(px(3.0))
        .outline_color(working.opacity(0.14))
        .outline_offset(px(offset))
}

/// The shadow under a list that opens over the page.
pub(super) fn raised() -> [BoxShadow; 1] {
    let is_dark = is_dark(&use_context::<Theme>().expect("the root provides the theme"));
    let share = if is_dark { 0.75 } else { 0.18 };

    [BoxShadow {
        offset_x: px(0.0),
        offset_y: px(18.0),
        blur: px(40.0),
        spread: px(-12.0),
        color: colour(dark).opacity(share).dark.into(),
        inset: false,
    }]
}
