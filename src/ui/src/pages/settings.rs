//! The page of the settings: how many runs work at once, which flow keeps, and the token that the page keeps.

use flow_api::Runs as _;
use nsh_core::prelude::*;

use crate::act::{Caller, Sending};
use crate::look::{self, Step};
use crate::store::{self, Feed};
use crate::{address, token};

/// The page: `Runs at once`, then `The token`, which a window launched with its client does not show: it has no token
/// of its own to forget.
pub(crate) fn settings() -> impl IntoElement {
    view()
        .max_w(px(720.0))
        .gap(px(look::PARTS))
        .child(look::title("Settings"))
        .child(
            view()
                .child(parallel())
                .children((!address::launched()).then(the_token)),
        )
}

/// A setting over a line: its `name` and what it is, in `quiet`, then what changes it, `control`.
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
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(look::name(name))
                .child(look::aside(about)),
        )
        .child(control)
}

/// The most runs at once that `+` gives: flow may have more, by its settings.
const MOST: u32 = 16;

/// `Runs at once`: flow's count, as the stream or the answer to a press brings it, between a button `−` and a button
/// `+`, then a button back to the one of the settings while flow's is another. A press gives flow the next count, from
/// the one that it has. They take nothing while a call is on its way, be it from this page before it was closed, nor
/// while the stream is not live.
fn parallel() -> View {
    let caller = use_context::<Caller>();
    let sending = signal(Sending::Not);
    let closed = {
        let has_caller = caller.is_some();

        move || !has_caller || store::feed() != Feed::Live || store::changes().is_none()
    };
    let give = move |count: Option<u32>| {
        // A press that comes before the buttons are closed finds the last one on its way.
        if untracked(store::changes).is_none() {
            return;
        }

        if let Some(caller) = &caller {
            store::start_change();
            caller.call(sending, move |api| async move {
                let answer = api.runs().set_parallel(count).await;

                if let Ok(now) = &answer {
                    store::set_parallel(*now);
                }

                store::end_change();
                answer.map(|_| Sending::Sent)
            });
        }
    };
    let step = {
        let give = give.clone();

        move |step: Step, label: &'static str, next: fn(u32) -> Option<u32>| {
            let give = give.clone();
            let next = move || store::parallel().and_then(|parallel| next(parallel.count));

            look::step(step)
                .accessibility_label(label)
                .disabled(move || closed() || next().is_none())
                .on_press(move |_: &()| {
                    if let Some(count) = untracked(next) {
                        give(Some(count));
                    }
                })
        }
    };
    let back = move || {
        let give = give.clone();
        let default = store::parallel()
            .filter(|parallel| parallel.count != parallel.default)?
            .default;

        Some(
            look::quiet(format!("Back to {default}"))
                .disabled(closed)
                .on_press(move |_: &()| give(None)),
        )
    };
    // The buttons stay as the count changes, so that the one that has the focus keeps it.
    let control = when(
        move || store::parallel().is_some(),
        move || {
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(look::stepper(
                    step(Step::Less, "One run less at once", |count| {
                        count.checked_sub(1)
                    }),
                    look::count(|| {
                        store::parallel().map_or_else(String::new, |it| it.count.to_string())
                    })
                    .test_id("count"),
                    step(Step::More, "One more run at once", |count| {
                        (count < MOST).then_some(count + 1)
                    }),
                ))
                .child(dynamic(back.clone()))
        },
    );

    setting(
        "Runs at once",
        "How many runs work at the same time. The others wait in the queue.",
        view().child(control).child(when(
            move || store::parallel().is_none(),
            move || look::aside("Known once the stream is live."),
        )),
    )
}

/// `The token`: the page keeps it, and a button forgets it, so that the page asks for it again.
fn the_token() -> View {
    setting(
        "The token",
        "The page keeps it. Forget it, and the page asks for it again.",
        look::quiet("Forget the token").on_press(|_: &()| token::forget()),
    )
}
