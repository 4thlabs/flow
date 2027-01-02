//! The page that asks for the token of flow, before a page that was not launched with it calls flow.

use nsh_base::title_bar;
use nsh_core::prelude::*;

use crate::theme::colour;
use crate::{look, token};

/// The field of the token, the button that gives it, and why flow refused the last one.
pub(crate) fn token() -> impl IntoElement {
    let typed = signal(String::new());
    let give = move || token::give(&typed.get_untracked());

    look::root()
        .items_center()
        // It holds nothing: it keeps the page below the buttons of the window, and takes no room elsewhere.
        .child(title_bar().self_stretch())
        .child(
            view()
                .w_full()
                .max_w(px(560.0 + 2.0 * look::MARGIN))
                .px(px(look::MARGIN))
                .py(px(look::TOP))
                .gap(px(look::PARTS))
                .child(look::mark())
                .child(look::aside(
                    "Give the token that `flow token` printed: the page sends it to flow, and keeps it.",
                ))
                .child(
                    look::field()
                        .value(move || typed.get())
                        .on_change(move |text: &str| typed.set(text.to_owned()))
                        .on_submit(move |_: &str| give())
                        .masked(true)
                        .label("The token"),
                )
                .child(dynamic(move || {
                    token::refusal()
                        .map(|why| look::plain(why).text_color(colour(|theme| theme.attention)))
                }))
                .child(
                    look::quiet("Give the token")
                        .on_press(move |_: &()| give())
                        .self_start(),
                ),
        )
}
