//! The page that asks for the token of flow, before a page that was not launched with it calls flow.

use nsh_base::{button, input};
use nsh_core::LineHeight;
use nsh_core::prelude::*;

use crate::theme::colour;
use crate::token;

/// The field of the token, the button that gives it, and why flow refused the last one.
pub(crate) fn token() -> impl IntoElement {
    let typed = signal(String::new());
    let give = move || token::give(&typed.get_untracked());
    let (text_ink, quiet) = (colour(|theme| theme.text), colour(|theme| theme.quiet));

    view()
        .flex_1()
        .bg(colour(|theme| theme.ground))
        .text_color(text_ink)
        .items_center()
        .p(px(24.0))
        .child(
            view()
                .w_full()
                .max_w(px(560.0))
                .gap(px(16.0))
                .child(
                    text("flow")
                        .text_size(px(28.0))
                        .line_height(LineHeight::Multiple(1.0))
                        .font_weight(FontWeight::EXTRA_BOLD),
                )
                .child(
                    text("Give the token that `flow token` printed: the page sends it to flow, and keeps it.")
                        .text_size(px(16.0))
                        .text_color(quiet),
                )
                .child(
                    input()
                        .value(move || typed.get())
                        .on_change(move |text: &str| typed.set(text.to_owned()))
                        .on_submit(move |_: &str| give())
                        .masked(true)
                        .label("The token")
                        .min_h(px(44.0))
                        .px(px(16.0))
                        .rounded(px(10.0))
                        .bg(colour(|theme| theme.panel))
                        .border_1()
                        .border_color(colour(|theme| theme.edge))
                        .text_color(text_ink),
                )
                .child(dynamic(move || {
                    token::refusal().map(|why| {
                        text(why)
                            .text_size(px(15.0))
                            .text_color(colour(|theme| theme.attention))
                    })
                }))
                .child(
                    button()
                        .on_press(move |_: &()| give())
                        .self_start()
                        .min_h(px(44.0))
                        .px(px(20.0))
                        .rounded(px(22.0))
                        .bg(colour(|theme| theme.selected))
                        .border_1()
                        .border_color(colour(|theme| theme.edge))
                        .active(|style| style.opacity(0.85))
                        .justify_center()
                        .child(
                            text("Give the token")
                                .font_weight(FontWeight::BOLD)
                                .text_color(text_ink),
                        ),
                ),
        )
}
