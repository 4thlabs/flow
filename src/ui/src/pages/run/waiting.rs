//! What waits for the user in the open run, its questions or its pause, above its panels: a panel that folds into one
//! line, so that the panels below it take its room.

use nsh_base::collapsible;
use nsh_core::prelude::*;

use crate::look;
use crate::theme::colour;

/// How much of the height of the window it takes at most: past it, it scrolls on its own.
const MOST: f32 = 0.5;

/// A panel in `attention`, named `id` for the tests, which says `title`, then `content`, while it `is_open`, and else
/// `brief` alone, on one line: a press on it goes from one to the other.
pub(super) fn waiting(
    id: &str,
    title: String,
    brief: String,
    is_open: Signal<bool>,
    content: impl IntoElement,
) -> impl IntoElement {
    let (ink, attention) = (colour(|theme| theme.text), colour(|theme| theme.attention));
    let label = {
        let (title, brief) = (title.clone(), brief.clone());

        move || {
            let label = if is_open.get() { &title } else { &brief };

            Some(SharedString::from(label.clone()))
        }
    };
    let said = dynamic(move || match is_open.get() {
        true => look::heading(title.clone()).text_color(ink).into_element(),
        false => look::name(brief.clone())
            .text_color(attention)
            .truncate()
            .into_element(),
    });
    let head = look::folds(move || is_open.get(), said)
        .accessibility_label(label)
        .on_press(move |_: &()| is_open.update(|open| *open = !*open));

    look::waits()
        .test_id(id)
        .mx(px(look::MARGIN))
        .mb(px(look::PARTS))
        .p(px(0.0))
        .overflow_hidden()
        .flex_shrink(0.0)
        .child(
            scroll()
                .flex_grow(0.0)
                .max_h(move || window().height * MOST)
                .child(
                    collapsible()
                        .open(is_open)
                        .p(px(look::inside()))
                        .gap(px(12.0))
                        .child(head)
                        .content(content),
                ),
        )
}
