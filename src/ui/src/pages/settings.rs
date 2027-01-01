//! The page of the settings: how many runs work at once, which flow keeps, and the token that the page keeps.

use flow_api::Runs as _;
use nsh_core::prelude::*;

use crate::act::Caller;
use crate::store::{self, Feed};
use crate::theme::colour;
use crate::{address, look, token};

/// The page: `Runs at once`, then `The token`, which a window launched with its client does not show: it has no token
/// of its own to forget.
pub(crate) fn settings() -> impl IntoElement {
    view()
        .max_w(px(720.0))
        .gap(px(18.0))
        .child(look::title("Settings"))
        .child(
            view()
                .child(parallel())
                .children((!address::launched()).then(the_token)),
        )
}

/// A setting over a line: its `name` in bold and what it is, in `quiet`, then what changes it, `control`.
fn setting(name: &'static str, about: &'static str, control: impl IntoElement) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .py(px(18.0))
        .border_t_1()
        .border_t_color(colour(|theme| theme.line))
        .child(
            view()
                .basis(px(320.0))
                .flex_grow(1.0)
                .gap(px(4.0))
                .child(text(name).font_weight(FontWeight::BOLD))
                .child(text(about).text_color(colour(|theme| theme.quiet))),
        )
        .child(control)
}

/// `Runs at once`: the count of flow, which a change sets, and a button back to the one of the settings while it is
/// another. They take nothing while the stream is not live, or before flow has answered. The stream brings the count
/// that flow took.
fn parallel() -> View {
    let caller = use_context::<Caller>();
    let closed = {
        let has_caller = caller.is_some();

        move || !has_caller || store::feed() != Feed::Live
    };
    let set = move |count: Option<u32>| {
        if let Some(caller) = &caller {
            caller.call(move |api| async move { api.runs().set_parallel(count).await });
        }
    };
    let changed = {
        let set = set.clone();

        move |value: &Option<f64>| {
            // A count as it is typed: nothing until it is a whole number of runs.
            if let Some(count) = value.and_then(whole) {
                set(Some(count));
            }
        }
    };
    let control = dynamic(move || {
        let Some(parallel) = store::parallel() else {
            return text("Known once the stream is live.")
                .text_color(colour(|theme| theme.quiet))
                .into_element();
        };
        let back = (parallel.count != parallel.default).then(|| {
            let set = set.clone();

            look::quiet(format!("Back to {}", parallel.default))
                .disabled(closed)
                .on_press(move |_: &()| set(None))
        });

        view()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(
                look::count()
                    .min(Some(0.0))
                    .value(Some(f64::from(parallel.count)))
                    .disabled(closed)
                    .accessibility_label("Runs at once")
                    .on_change(changed.clone()),
            )
            .children(back)
            .into_element()
    });

    setting(
        "Runs at once",
        "How many runs work at the same time. The others wait in the queue.",
        control,
    )
}

/// `value` as a count of runs, when it is a whole number from 0.
fn whole(value: f64) -> Option<u32> {
    let whole = value.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&value);

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number from 0 to the largest count"
    )]
    whole.then_some(value as u32)
}

/// `The token`: the page keeps it, and a button forgets it, so that the page asks for it again.
fn the_token() -> View {
    setting(
        "The token",
        "The page keeps it. Forget it, and the page asks for it again.",
        look::quiet("Forget the token").on_press(|_: &()| token::forget()),
    )
}
