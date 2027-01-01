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
    look::lined()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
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

/// The most runs at once that the field takes.
const MOST: u32 = 16;

/// `Runs at once`: the count being chosen, which the field shows, and a button back to the one of the settings while
/// flow's is another. The field stays, and only the button comes and goes. A key or a step of its buttons changes the
/// count chosen, which is sent once it is given: on Return, as the field is left, or at once on a step made without the
/// focus, as the buttons never take it. While the field does not have the focus, the count chosen follows the one that
/// the stream brings. They take nothing while the stream is not live, or before flow has answered.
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
    // The count chosen, whether it is not sent yet, and whether the field has the focus: a change without it is a step
    // of a button.
    let chosen = signal(None::<f64>);
    let changed = stored(false);
    let focused = stored(false);
    let send = {
        let set = set.clone();

        move || {
            if !changed.replace(false) {
                return;
            }

            if let Some(count) = chosen.get_untracked().and_then(whole) {
                set(Some(count));
            }
        }
    };

    effect(move || {
        let count = store::parallel().map(|parallel| f64::from(parallel.count));

        if !focused.get() {
            chosen.set(count);
        }
    });

    let field = move || {
        let (stepped, left, given) = (send.clone(), send.clone(), send.clone());

        look::count()
            .min(Some(0.0))
            .max(Some(f64::from(MOST)))
            .value(move || chosen.get())
            .disabled(closed)
            .accessibility_label("Runs at once")
            .on_focus(move |_: &()| {
                focused.replace(true);
            })
            .on_change(move |value: &Option<f64>| {
                chosen.set(*value);
                changed.replace(true);

                if !focused.get() {
                    stepped();
                }
            })
            .on_blur(move |_: &()| {
                focused.replace(false);
                left();

                // A field left with no count in it shows flow's again.
                if chosen.get_untracked().and_then(whole).is_none() {
                    chosen.set(store::parallel().map(|parallel| f64::from(parallel.count)));
                }
            })
            .on_submit(move |value: &Option<f64>| {
                chosen.set(*value);
                changed.replace(true);
                given();
            })
    };
    let back = move || {
        let set = set.clone();

        dynamic(move || {
            let parallel =
                store::parallel().filter(|parallel| parallel.count != parallel.default)?;
            let set = set.clone();

            Some(
                look::quiet(format!("Back to {}", parallel.default))
                    .disabled(closed)
                    .on_press(move |_: &()| set(None)),
            )
        })
    };
    let control = when(
        move || store::parallel().is_some(),
        move || {
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(field())
                .child(back())
        },
    );

    setting(
        "Runs at once",
        "How many runs work at the same time. The others wait in the queue.",
        view().child(control).child(when(
            move || store::parallel().is_none(),
            move || text("Known once the stream is live.").text_color(colour(|theme| theme.quiet)),
        )),
    )
}

/// `value` as a count of runs, when it is a whole number from 0 to the most the field takes.
fn whole(value: f64) -> Option<u32> {
    let whole = value.fract() == 0.0 && (0.0..=f64::from(MOST)).contains(&value);

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number from 0 to the most runs at once"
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
