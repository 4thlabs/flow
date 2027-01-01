//! What is asked once more before an action that cannot be undone: nsh-base's dialog, as an alert, which the shell shows
//! above everything, so that it outlives the part that asks.

use std::rc::Rc;

use nsh_base::dialog;
use nsh_core::prelude::*;

use crate::look;

/// The width of the dialog, where the window has the room.
const WIDTH: f32 = 420.0;

/// What a dialog says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Words {
    /// The question, its title.
    pub(crate) title: String,
    /// What the action does, in full.
    pub(crate) text: String,
    /// The button that does nothing.
    pub(crate) keep: &'static str,
    /// The button of the action.
    pub(crate) act: &'static str,
}

/// What is asked, and what takes the answer: whether the user chose the action.
#[derive(Clone)]
pub(crate) struct Asked {
    pub(crate) words: Words,
    pub(crate) answer: Rc<dyn Fn(bool)>,
}

/// The same answer, not one that does the same: a signal compares what it holds.
impl PartialEq for Asked {
    fn eq(&self, other: &Self) -> bool {
        self.words == other.words && Rc::ptr_eq(&self.answer, &other.answer)
    }
}

/// The dialog of what is `asked`, while something is. No control has the focus as it opens, so that a Return too many
/// chooses nothing. Escape chooses nothing either, and a press beside the card leaves it.
pub(crate) fn confirm(asked: Signal<Option<Asked>>) -> impl IntoElement {
    dynamic(move || {
        let Asked { words, answer } = asked.get()?;
        let choose = move |is_chosen: bool| {
            let answer = answer.clone();

            move || answer(is_chosen)
        };
        let button = |label, is_chosen| {
            let choose = choose(is_chosen);

            look::quiet(label).on_press(move |_: &()| choose())
        };

        Some(
            dialog()
                .role(AccessibilityRole::AlertDialog)
                .label(words.title.clone())
                .accessibility_description(words.text.clone())
                .animation(ModalAnimation::Fade)
                .auto_focus(false)
                .close_on_backdrop_press(false)
                .on_cancel(choose(false))
                .flex_1()
                .child(look::scrim(
                    look::card(WIDTH)
                        .test_id("asked")
                        .child(look::heading(words.title))
                        .child(scroll().flex_shrink(1.0).child(look::aside(words.text)))
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .justify_end()
                                .gap(px(8.0))
                                .child(button(words.keep, false))
                                .child(button(words.act, true)),
                        ),
                )),
        )
    })
}
