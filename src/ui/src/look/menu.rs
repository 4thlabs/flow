//! What opens over the page to be chosen in: the surface of a list, a menu and its items.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/menu.tsx`, `look/overlay.ts` and `popup.tsx`.

use nsh_base::{
    MenuElement, MenuItemElement, MenuSeparatorElement, menu, menu_item, menu_separator,
};
use nsh_core::element::StyleRefinement;
use nsh_core::overlay::Align;
use nsh_core::prelude::*;

use super::finish::{DIMMED, raised, veil};
use super::icon::{CHOSEN, drawn};
use super::sizes::sizes;
use crate::theme::colour;

/// The ground behind the list on a touch screen, where it opens from the bottom: with a pointer, the page stays as it
/// is.
pub(super) fn behind(style: StyleRefinement) -> StyleRefinement {
    if is_desktop() {
        style
    } else {
        style.bg(colour(|theme| theme.well).opacity(0.6))
    }
}

/// The surface of the list of a choice, and of a menu: a popup beside its trigger, or a sheet at the bottom of a touch
/// screen.
pub(super) fn popup(style: StyleRefinement) -> StyleRefinement {
    let style = style
        .bg(colour(|theme| theme.panel))
        .text_color(colour(|theme| theme.text))
        .border_color(veil(0.1));

    if is_desktop() {
        style
            .border_1()
            .rounded(px(12.0))
            .p(px(6.0))
            .shadow(raised())
    } else {
        style
            .border_t_1()
            .rounded_t(px(20.0))
            .px(px(10.0))
            .pt(px(10.0))
            .pb(px(34.0))
    }
}

/// A menu, nsh-base's `menu`, that `trigger` opens, its end under the one of the trigger: its [`item`]s on the surface
/// of the list of a choice. With a pointer it opens beside the trigger, and on a touch screen from the bottom of the
/// screen.
pub(crate) fn opens(trigger: impl IntoElement) -> MenuElement {
    menu()
        .trigger(trigger)
        .align(Align::End)
        .offset(px(4.0))
        .margin(px(8.0))
        .backdrop_style(behind)
        .popup_style(|style| {
            let style = popup(style);

            if is_desktop() {
                style.min_w(px(200.0))
            } else {
                style
            }
        })
}

/// An item of a menu, nsh-base's `menu_item`, which says `label`, after the room of a mark: one that is `checked`, or
/// not, has the mark while it is. It is on `selected` under the pointer and the keys, and dimmed while it takes no
/// press.
pub(crate) fn item(
    label: &'static str,
    checked: impl Fn() -> Option<bool> + 'static,
) -> MenuItemElement {
    let sizes = sizes();
    let size = sizes.item;
    let lit = colour(|theme| theme.selected);

    menu_item()
        .checked(checked)
        .accessibility_label(label)
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .min_h(px(size.height))
        .px(px(size.pad))
        .rounded(px(7.0))
        .hover(move |style| style.bg(lit))
        .focus(move |style| style.bg(lit))
        .active(|style| style.bg(veil(0.1)))
        .disabled_style(|style| style.opacity(DIMMED))
        .indicator_style(move |style| {
            style
                .w(px(sizes.icon))
                .opacity(0.0)
                .checked(|style| style.opacity(1.0))
        })
        .indicator(drawn(CHOSEN, sizes.icon).text_color(colour(|theme| theme.quiet)))
        .child(text(label).text_size(px(size.text)))
}

/// The line between two groups of items of a menu.
pub(crate) fn apart() -> MenuSeparatorElement {
    menu_separator()
        .h(px(1.0))
        .mx(px(4.0))
        .my(px(5.0))
        .bg(colour(|theme| theme.line))
}
