//! The refusals of flow, each in a toast, as flow says it, until the user dismisses it. A part that calls flow gives
//! its refusal here, and the shell shows them, above everything.

use nsh_base::{Anchor, ToastTransitionStatus, toast, toast_stack};
use nsh_core::prelude::*;

use crate::look;

/// The width of a toast, where the window has the room.
const WIDTH: f32 = 360.0;

/// The refusals shown, oldest first, each with its number, and the number of the next one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Shown {
    refusals: Vec<(u64, String)>,
    next: u64,
}

fn shown() -> Signal<Shown> {
    global::<Shown>()
}

/// Shows `why` flow refused a call, as it says it, or why nothing was sent.
pub(crate) fn refused(why: String) {
    shown().update(|shown| {
        shown.refusals.push((shown.next, why));
        shown.next += 1;
    });
}

/// Takes the refusal `number` away.
fn dismiss(number: u64) {
    shown().update(|shown| shown.refusals.retain(|(known, _)| *known != number));
}

/// The toasts of the refusals, at the bottom right of the window. Escape dismisses the newest, a swipe or its button
/// the one it is on.
pub(crate) fn refusals() -> impl IntoElement {
    let newest = move || {
        let newest = shown().with(|shown| shown.refusals.last().map(|(number, _)| *number));

        if let Some(number) = newest {
            dismiss(number);
        }
    };

    // An overlay is a fixed box of the window: this one is its corner, so that it takes no press elsewhere. On a narrow
    // window, it leaves the same space on its two sides.
    let width = || px(WIDTH.min(window().width.0 - 2.0 * look::TOP));

    overlay()
        .absolute()
        .right(px(look::TOP))
        .bottom(px(look::TOP))
        .w(move || Length::from(width()))
        .child(
            toast_stack()
                .placement(Anchor::BottomRight)
                .on_cancel(newest)
                .child(each(
                    move || shown().with(|shown| shown.refusals.clone()),
                    |(number, _)| *number,
                    |refusal, _| {
                        let (number, why) = refusal.get_untracked();

                        toast()
                            .transition_status(ToastTransitionStatus::Present)
                            .accessibility_label(Some(SharedString::from(why.clone())))
                            .on_dismiss_request(move || dismiss(number))
                            .child(
                                look::floating(look::waits())
                                    .test_id("refusal")
                                    .child(look::plain(why))
                                    .child(
                                        look::quiet("Dismiss")
                                            .self_end()
                                            .on_press(move |_: &()| dismiss(number)),
                                    ),
                            )
                    },
                )),
        )
}
