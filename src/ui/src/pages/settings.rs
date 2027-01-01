//! The page of the settings: how many runs work at once, which flow keeps, and the token that the page keeps.

use flow_api::Runs as _;
use nsh_core::prelude::*;

use crate::act::{Caller, Sending};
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

/// The most runs at once that the field takes, unless flow runs more, or its settings say more.
const MOST: u32 = 16;

/// `Runs at once`: the count being chosen, which the field shows, and a button back to the one of the settings while
/// flow's is another. The field stays, and only the button comes and goes. A key or a step of its buttons changes the
/// count chosen, which is given to flow once the user gives it: on Return, as the field is left, or at once on a step
/// made without the focus, as the buttons never take it. A count given while a call is on its way waits for its end,
/// and one that is flow's already is not sent. While the field does not have the focus, the count chosen follows the
/// one that the stream brings, and takes it again when flow refuses a call; a field left with nothing to send takes it
/// too. They take nothing while the stream is not live, or before flow has answered: a count typed then is dropped.
fn parallel() -> View {
    let caller = use_context::<Caller>();
    let closed = {
        let has_caller = caller.is_some();

        move || !has_caller || store::feed() != Feed::Live
    };
    // Where the last call of the setting is.
    let sending = signal(Sending::Not);
    let set = move |count: Option<u32>| {
        if let Some(caller) = &caller {
            caller.call(sending, move |api| async move {
                api.runs().set_parallel(count).await
            });
        }
    };
    // The count chosen, whether the user changed it since it was given, the count given while a call was on its way,
    // whether the field has the focus, as a change without it is a step of a button, and whether a count was sent
    // while it had it.
    let chosen = signal(None::<f64>);
    let changed = stored(false);
    let pending = stored(None::<u32>);
    let focused = stored(false);
    let sent = stored(false);
    let flows = move || store::parallel().map(|parallel| f64::from(parallel.count));
    // Gives flow `count`: whether it is sent, or waits for the call on its way. Nothing while the stream is not live,
    // and the field shows flow's count again, nor when it is flow's count already.
    let give = {
        let set = set.clone();

        move |count: u32| {
            untracked(|| {
                if closed() {
                    chosen.set(flows());
                    return false;
                }

                if flows() == Some(f64::from(count)) {
                    return false;
                }

                if sending.get() == Sending::Going {
                    pending.replace(Some(count));
                } else {
                    set(Some(count));
                }

                sent.replace(true);
                true
            })
        }
    };
    // Gives the count chosen, when the user changed it and it is a whole count: whether it is given.
    let send = {
        let give = give.clone();

        move || {
            let count = chosen.get_untracked().and_then(whole);

            changed.replace(false) && count.is_some_and(give.clone())
        }
    };

    effect(move || {
        let count = flows();

        if !focused.get() {
            chosen.set(count);
        }
    });
    // The end of a call: the count given meanwhile goes, or after a refusal, the field shows flow's count again.
    effect(move || {
        let now = sending.get();

        if now == Sending::Going {
            return;
        }

        if let Some(count) = pending.replace(None) {
            give(count);
        } else if now == Sending::Not && !focused.get() {
            chosen.set(untracked(flows));
        }
    });

    let field = move || {
        let (stepped, left, given) = (send.clone(), send.clone(), send.clone());

        look::count()
            .min(Some(0.0))
            // nsh holds a count to the maximum as the field is left: never below one of flow.
            .max(move || {
                let most = store::parallel().map_or(MOST, |parallel| {
                    MOST.max(parallel.count).max(parallel.default)
                });

                Some(f64::from(most))
            })
            .value(move || chosen.get())
            .disabled(closed)
            .accessibility_label("Runs at once")
            .on_focus(move |_: &()| {
                focused.replace(true);
                sent.replace(false);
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

                // With nothing to send, the field shows flow's count, which may have changed while it had the focus:
                // unless it shows a count given with it, which the stream brings, or the refusal takes back.
                let kept = left() || (sent.get() && sending.get_untracked() != Sending::Not);

                if !kept {
                    chosen.set(flows());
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

/// `value` as a count of runs, when it is a whole number that flow can take.
fn whole(value: f64) -> Option<u32> {
    let whole = value.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&value);

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number from 0 to the most that a u32 holds"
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
