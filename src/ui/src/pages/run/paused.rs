//! What went wrong when the open run is paused, above everything else in it: why, in full, the button that restarts
//! its task, and the field whose words go to its agent.

use flow_api::{ApiClient, Runs as _, Status};
use nsh_core::prelude::*;

use crate::act::{self, Caller, Sending};
use crate::kept::Kept;
use crate::look;
use crate::pages::run::waiting::waiting;
use crate::store;

/// The words for the agent of a run that flow has not taken: those that the user types while the run is paused, and an
/// answer that did not reach the agent. They go only once flow takes them, or another answer in the place of the one
/// that it did not take, or as the user empties them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Unsent {
    words: Signal<String>,
    /// The answer that was put in `words` last, which another one that fails replaces: what the user typed stays.
    failed: Signal<String>,
}

impl Unsent {
    /// No words.
    pub(crate) fn new() -> Self {
        Self {
            words: signal(String::new()),
            failed: signal(String::new()),
        }
    }

    /// Sends `said` to the agent of the run `name`, by the route `say`. When flow does not take it, it is kept, unless
    /// the user typed other words. Those stay, whatever flow answers, and so does what the user types meanwhile.
    ///
    /// # Errors
    ///
    /// When flow does not answer, or refuses.
    pub(crate) async fn say(
        self,
        api: ApiClient,
        name: String,
        said: String,
    ) -> Result<Sending, quoll::Error> {
        let before = self.words.get_untracked();
        let is_sent = before == said;
        // Nothing that the user typed is there: no words, or an answer that failed.
        let is_free = before.trim().is_empty() || before == self.failed.get_untracked();
        let answer = api.runs().say(name, said.clone()).await;

        if self.words.get_untracked() == before {
            match answer {
                Ok(_) if is_sent || is_free => self.words.set(String::new()),
                Err(_) if is_free => {
                    self.failed.set(said.clone());
                    self.words.set(said);
                }
                _ => {}
            }
        }

        answer.map(|_| Sending::Sent)
    }
}

/// Why the open run is paused, and what the user does about it: the words for its agent, and where the calls that
/// restart its task and that send them are.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stuck {
    name: String,
    why: String,
    unsent: Unsent,
    restarting: Signal<Sending>,
    saying: Signal<Sending>,
    /// Whether the user has not folded it.
    is_open: Signal<bool>,
}

/// What keeps the open run paused, none while it is not. The shell makes it, and keeps what the user does about each
/// pause while another section or another run is open. The words for the agent, of `words`, are those of the run: a new
/// pause shows those that were not sent.
pub(crate) fn stuck(words: Kept<String, Unsent>) -> Memo<Option<Stuck>> {
    let kept = Kept::here();

    computed(move || {
        let detail = store::open_detail()?;
        let Status::Paused { why } = detail.run.status else {
            return None;
        };
        let name = detail.run.name;
        let unsent = words.of(name.clone(), Unsent::new);

        Some(
            kept.of((name.clone(), detail.run.since, why.clone()), || Stuck {
                name,
                why,
                unsent,
                restarting: signal(Sending::Not),
                saying: signal(Sending::Not),
                is_open: signal(true),
            }),
        )
    })
}

/// Why the open run is paused, while it is: nothing else.
pub(crate) fn paused(stuck: Memo<Option<Stuck>>) -> impl IntoElement {
    // Built untracked: only another pause builds it again.
    dynamic(move || stuck.get().map(|stuck| untracked(move || says(stuck))))
}

/// Why a run is paused: its task restarts, by the route `restart`, or its agent, while it is there, takes the user's
/// words, by the route `say`. flow refuses the words of an agent that is no longer there.
fn says(stuck: Stuck) -> impl IntoElement {
    let Stuck {
        name,
        why,
        unsent,
        restarting,
        saying,
        is_open,
    } = stuck;
    let Unsent { words, .. } = unsent;
    let caller = use_context::<Caller>();
    let restart = {
        let (caller, name) = (caller.clone(), name.clone());

        move || {
            let Some(caller) = caller.as_ref() else {
                return;
            };
            let name = name.clone();

            caller.call(restarting, move |api| async move {
                let run = api.runs().restart(name, None, None).await?;

                // flow answers with the run paused when its task did not start: paused the same way, it is the same
                // pause, which nothing shows afresh.
                Ok(match run.status {
                    Status::Paused { .. } => Sending::Not,
                    _ => Sending::Sent,
                })
            });
        }
    };
    let blank = move || words.with(|words| words.trim().is_empty());
    let cannot_say = {
        let closed = act::closed(saying);

        move || closed() || blank()
    };
    let say = {
        let cannot_say = cannot_say.clone();

        move || {
            let Some(caller) = caller.as_ref() else {
                return;
            };

            if untracked(&cannot_say) {
                return;
            }

            let (name, said) = (name.clone(), words.get_untracked());

            caller.call(saying, move |api| unsent.say(api, name, said));
        }
    };

    let brief = format!("Paused: {why}");
    let said = view()
        .gap(px(12.0))
        .child(look::plain(why))
        .child(
            look::action(
                |theme| theme.working,
                None,
                move || match restarting.get() {
                    Sending::Not => "Restart its task",
                    Sending::Going => "Restarting its task…",
                    Sending::Sent => "Its task restarts",
                },
            )
            .disabled(act::closed(restarting))
            .on_press(move |_: &()| restart())
            .self_start(),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    // An answer to several questions has several lines, and Return sends them, as in any field.
                    look::lines()
                        .submit_behavior(SubmitBehavior::BlurAndSubmit)
                        .test_id("words")
                        .value(move || words.get())
                        .on_change(move |text: &str| words.set(text.to_owned()))
                        .on_submit({
                            let say = say.clone();

                            move |_: &str| say()
                        })
                        .placeholder("Or words for its agent, while it is there")
                        .label("Words for its agent")
                        .basis(px(260.0))
                        .flex_grow(1.0)
                        .flex_shrink(1.0)
                        .min_w(px(0.0)),
                )
                .child(
                    look::quiet(move || match saying.get() {
                        Sending::Not => "Send to its agent",
                        Sending::Going => "Sending…",
                        Sending::Sent => "Sent to its agent",
                    })
                    .disabled(cannot_say)
                    .on_press(move |_: &()| say()),
                ),
        );

    waiting("paused", "Paused".to_owned(), brief, is_open, said)
}

#[cfg(test)]
mod tests;
