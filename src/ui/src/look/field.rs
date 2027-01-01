//! The fields: a text of one line or of several, a choice among items, and a count between its two buttons.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/field.tsx`, `look/listbox.tsx`, `look/overlay.ts` and `popup.tsx`.

use nsh_base::{ButtonElement, Input, SelectElement, SelectEntry, button, input, select};
use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

use super::finish::{DIMMED, raised, veil};
use super::icon::{CHOSEN, DOWN, LESS, MORE, drawn};
use super::sizes::{CORNER, sizes};
use crate::theme::colour;

/// A field, nsh-base's `input`, framed as every field is. Its placeholder is in `quiet`, its caret in `working`.
pub(crate) fn field() -> Input {
    let working = colour(|theme| theme.working).dark;

    framed(input())
        .min_h(px(sizes().field.height))
        .focus(focused)
        .disabled_style(|style| style.opacity(DIMMED))
        .placeholder_color(colour(|theme| theme.quiet).dark)
        .caret_color(working)
        .selection_color(working.opacity(0.3))
}

/// A field of several lines, which grows with them: with one, it is as high as any field.
pub(crate) fn lines() -> Input {
    let sizes = sizes();
    // What one line leaves of the height of a field, in its edge of a point.
    let pad = (sizes.field.height - sizes.line) / 2.0 - 1.0;

    field()
        .multiline(true)
        .line_height(px(sizes.line))
        .py(px(pad))
}

/// A field of several lines, such as what an agent has to do, as high as a paragraph from the start.
pub(crate) fn area() -> Input {
    lines().min_h(px(150.0))
}

/// A choice among items, nsh-base's `select`, whose trigger is drawn as a field that says `said`, then a mark: its list
/// on `panel`, over a shadow, with `selected` under the item that the pointer or the keys are on, and a mark at the end
/// of the one chosen. A long name is cut in the trigger, which is one line high, and whole in the list. With a pointer
/// the list opens beside the trigger, and on a touch screen from the bottom of the screen.
pub(crate) fn choice(said: impl IntoReactive<SharedString>) -> SelectElement {
    let sizes = sizes();
    let quiet = colour(|theme| theme.quiet);
    let scrim = colour(|theme| theme.well).opacity(0.6);
    let item = sizes.item;

    select()
        .trigger(
            framed(view())
                .min_h(px(sizes.field.height))
                .focus_visible(focused)
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(text(said).flex_1().min_w(px(0.0)).truncate())
                .child(drawn(DOWN, sizes.icon).text_color(quiet)),
        )
        .offset(px(4.0))
        .margin(px(8.0))
        .backdrop_style(move |style| if is_desktop() { style } else { style.bg(scrim) })
        .popup_style(popup)
        // nsh's `focus:` is the item that the keys or the pointer are on.
        .item_class(
            "group rounded-[7px] transition-colors duration-100 focus:bg-accent active:opacity-70",
        )
        .render_item(move |entry: &SelectEntry| {
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .min_h(px(item.height))
                .px(px(item.pad))
                .py(px(5.0))
                .child(
                    text(entry.title.clone())
                        .text_size(px(item.text))
                        .flex_1()
                        .min_w(px(0.0)),
                )
                .child(drawn(CHOSEN, sizes.icon).text_color(quiet).app_class(Some(
                    SharedString::from("opacity-0 group-selected:opacity-100"),
                )))
        })
}

/// The surface of the list of a choice: a popup beside its trigger, or a sheet at the bottom of a touch screen.
fn popup(style: StyleRefinement) -> StyleRefinement {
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

/// The frame of a field, a text, a choice or a count: a veil of its edge, in this edge, its text in `text`.
fn framed<S: Styled>(style: S) -> S {
    let size = sizes().field;
    let edge = colour(|theme| theme.edge);

    style
        .px(px(size.pad))
        .rounded(px(CORNER))
        .bg(edge.opacity(0.16))
        .border_1()
        .border_color(edge)
        .text_size(px(size.text))
        .text_color(colour(|theme| theme.text))
        .outline(px(2.0))
        .outline_offset(px(-1.0))
        .outline_color(colour(|theme| theme.working).opacity(0.0))
        .transition_colors()
}

/// The edge of the field that has the keys, in `working`, two points wide.
fn focused(style: StyleRefinement) -> StyleRefinement {
    let working = colour(|theme| theme.working);

    style.border_color(working).outline_color(working)
}

/// What a button beside a count does to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// It takes one from it.
    Less,
    /// It adds one to it.
    More,
}

/// A count that two buttons change, in the frame of a field: the one that takes one, `less`, the `count`, then the one
/// that adds one, `more`, each button apart from the count by a line.
pub(crate) fn stepper(less: ButtonElement, count: Text, more: ButtonElement) -> View {
    let line = colour(|theme| theme.line);

    framed(view())
        .test_id("stepper")
        .px(px(0.0))
        .min_h(px(sizes().stepper.height))
        .flex_row()
        .items_stretch()
        .overflow_hidden()
        .child(less.border_r_1().border_r_color(line))
        .child(
            view()
                .min_w(px(sizes().stepper.height * 1.5))
                .items_center()
                .justify_center()
                .child(count),
        )
        .child(more.border_l_1().border_l_color(line))
}

/// A button of a [`stepper`], which moves its count by `step`.
pub(crate) fn step(step: Step) -> ButtonElement {
    let sizes = sizes();
    let working = colour(|theme| theme.working);
    let icon = match step {
        Step::Less => LESS,
        Step::More => MORE,
    };

    button()
        .w(px(sizes.stepper.pad))
        .items_center()
        .justify_center()
        .hit_slop(sizes.stepper.slop())
        .text_color(colour(|theme| theme.quiet))
        .transition()
        .hover(|style| style.bg(veil(0.08)))
        .active(|style| style.bg(veil(0.12)))
        // Inside its edge: the frame cuts what is around it.
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(-2.0))
                .outline_color(working)
        })
        .disabled_style(|style| style.opacity(DIMMED))
        .child(drawn(icon, sizes.icon))
}

/// The count of a [`stepper`]. Its digits are all as wide, so that it does not move as it changes.
pub(crate) fn count(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(sizes().stepper.text))
        .tabular_nums()
}
