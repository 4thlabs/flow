//! The questions of the open run, above everything else in it, and the answer that the user sends them.

use flow_api::Point;
use nsh_base::radio_group;
use nsh_core::prelude::*;

use crate::act::{self, Caller, Sending};
use crate::kept::Kept;
use crate::look;
use crate::pages::run::paused::Unsent;
use crate::pages::run::waiting::waiting;
use crate::runs::{self, Reply};
use crate::store;

/// The width that the detail of a question takes at most, so that its lines stay easy to read.
const DETAIL: f32 = 700.0;

/// The questions of the open run while it asks, and what the user does with them: what they reply to each, and where
/// the call of their answer is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Asking {
    name: String,
    questions: Vec<Point>,
    replies: Signal<Vec<Reply>>,
    sending: Signal<Sending>,
    unsent: Unsent,
    /// Whether the user has not folded them.
    is_open: Signal<bool>,
}

/// What the open run asks, none while it asks nothing. The shell makes it, and keeps what the user does with each
/// question, by its run and by when it was asked, while another section or another run is open. Each time the run asks,
/// even the same questions again, there is nothing replied yet. An answer that flow did not take goes to `words`, those
/// for the agent of each run.
pub(crate) fn asking(words: Kept<String, Unsent>) -> Memo<Option<Asking>> {
    let kept = Kept::here();

    computed(move || {
        let detail = store::open_detail()?;
        let questions = runs::questions(&detail);

        if questions.is_empty() {
            return None;
        }

        let name = detail.run.name;
        let asked = (name.clone(), detail.run.since, questions.clone());
        let unsent = words.of(name.clone(), Unsent::new);

        Some(kept.of(asked, || Asking {
            name,
            replies: signal(vec![Reply::default(); questions.len()]),
            questions,
            sending: signal(Sending::Not),
            unsent,
            is_open: signal(true),
        }))
    })
}

/// The questions of the open run while it asks, each in full, and the button that sends their answer: nothing while
/// it asks none.
pub(crate) fn question(asking: Memo<Option<Asking>>) -> impl IntoElement {
    // Built untracked: only another question builds it again.
    dynamic(move || asking.get().map(|asking| untracked(move || asks(asking))))
}

/// The questions of a run, and one button for all of them, which takes a press only once each question has its answer,
/// while the UI has its caller and the stream is live.
fn asks(asking: Asking) -> impl IntoElement {
    let Asking {
        name,
        questions,
        replies,
        sending,
        unsent,
        is_open,
    } = asking;
    let caller = use_context::<Caller>();
    let words = {
        let questions = questions.clone();

        move || replies.with(|replies| runs::answer(&questions, replies))
    };
    let closed = {
        let (words, closed) = (words.clone(), act::closed(sending));

        move || closed() || words().is_none()
    };
    let send = {
        let closed = closed.clone();

        move || {
            let (Some(caller), Some(words)) = (caller.as_ref(), untracked(&words)) else {
                return;
            };

            if untracked(&closed) {
                return;
            }

            let name = name.clone();

            caller.call(sending, move |api| unsent.say(api, name, words));
        }
    };
    let (last, first) = (questions.len() - 1, runs::asked(&questions[0]).to_owned());
    // One question is the title of its panel, and several have each their own below it.
    let (title, brief) = match questions.len() {
        1 => (first.clone(), first),
        count => (
            format!("{count} questions"),
            format!("{count} questions: {first}"),
        ),
    };
    let asked = view()
        .gap(px(look::PARTS))
        .children(questions.into_iter().enumerate().map(|(at, question)| {
            let button = (at == last).then(|| {
                let send = send.clone();

                look::action(
                    |theme| theme.attention,
                    None,
                    move || match sending.get() {
                        Sending::Not => "Send the answer",
                        Sending::Going => "Sending the answer…",
                        Sending::Sent => "The answer is sent",
                    },
                )
                .disabled(closed.clone())
                .on_press(move |_: &()| send())
            });

            one(&question, at, last > 0, replies, send.clone(), button)
        }));

    waiting("question", title, brief, is_open, asked)
}

/// The question `at`, in full: what it asks, when it `has_title`, its detail, its options, then the field for the
/// user's own words, and `button` beside it.
fn one<Send: Fn() + 'static, Button: IntoElement>(
    question: &Point,
    at: usize,
    has_title: bool,
    replies: Signal<Vec<Reply>>,
    send: Send,
    button: Option<Button>,
) -> impl IntoElement + use<Send, Button> {
    let asked = runs::asked(question).to_owned();
    let options = runs::options(question).to_vec();

    view()
        .gap(px(12.0))
        .child(
            view()
                .gap(px(look::NAMED))
                .children(has_title.then(|| look::heading(asked.clone())))
                .children(
                    runs::detail(question)
                        .map(|detail| look::aside(detail.to_owned()).max_w(px(DETAIL))),
                ),
        )
        .children((!options.is_empty()).then(|| {
            radio_group()
                .accessibility_label(asked)
                .gap(px(6.0))
                .children(options.into_iter().map(move |option| {
                    let checked = option.clone();

                    look::option(
                        option.clone(),
                        |theme| theme.attention,
                        move || {
                            replies.with(|replies| replies[at].chosen.as_ref() == Some(&checked))
                        },
                    )
                    .on_change(move |_: &bool| {
                        replies.update(|replies| replies[at].chosen = Some(option.clone()));
                    })
                }))
        }))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    look::field()
                        .test_id(&format!("words-{at}"))
                        .value(move || replies.with(|replies| replies[at].typed.clone()))
                        .on_change(move |typed: &str| {
                            replies.update(|replies| replies[at].typed = typed.to_owned());
                        })
                        .on_submit(move |_: &str| send())
                        .placeholder("Or in your own words")
                        .label("Or in your own words")
                        .basis(px(260.0))
                        .flex_grow(1.0)
                        .flex_shrink(1.0)
                        .min_w(px(0.0)),
                )
                .children(button),
        )
}

#[cfg(test)]
mod tests;
