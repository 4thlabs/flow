//! The page that starts a run: the user chooses its repository and its workflow, names it, says what to do, and starts
//! it. The run comes in the list by the stream, as any other.

use flow_api::{NewRun, Runs as _, WorkflowSummary};
use nsh_base::{SelectItem, SelectValue, radio_group};
use nsh_core::prelude::*;

use crate::act::{self, Caller, Sending};
use crate::components::listed;
use crate::theme::colour;
use crate::{look, runs, store};

/// The value of the last item of the repositories, which shows a field for one that no run has: no repository is
/// named with a space.
const ANOTHER: &str = "another repository";

/// What the user typed to start a run: the run, and whether its repository is another one than those known.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Draft {
    typed: Signal<NewRun>,
    another: Signal<bool>,
}

impl Draft {
    /// Nothing typed yet.
    pub(crate) fn new() -> Self {
        Self {
            typed: signal(NewRun {
                workflow: String::new(),
                repo: String::new(),
                subject: String::new(),
                title: None,
                brief: String::new(),
                worktree: None,
            }),
            another: signal(false),
        }
    }
}

/// What the user typed, where the call that starts the run is, and what it sent.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Form {
    draft: Draft,
    sending: Signal<Sending>,
    started: Signal<Option<NewRun>>,
}

/// The form of `draft`. The shell makes it, so that it outlives the page, which goes as another section opens; the
/// draft outlives the shell, and a call does not. Once flow takes a run, the words that still hold what was sent go,
/// and the choices stay for another run. What the user typed meanwhile is another run already, which takes a press at
/// once.
pub(crate) fn form(draft: Draft) -> Form {
    let form = Form {
        draft,
        sending: signal(Sending::Not),
        started: signal(None),
    };
    let typed = draft.typed;

    effect(move || {
        if form.sending.get() != Sending::Sent {
            return;
        }

        let Some(run) = form.started.get_untracked() else {
            return;
        };

        if typed.with_untracked(runs::new_run).as_ref() != Some(&run) {
            form.sending.set(Sending::Not);
        }

        typed.update(|typed| runs::forget_started(typed, &run));
    });
    form
}

/// The page of `form`, on the runs that the store knows and the workflows that flow lists. `Start the run` takes a
/// press once the form gives a run to start and the stream is live.
pub(crate) fn start(form: Form) -> impl IntoElement {
    let Form {
        draft: Draft { typed, another },
        sending,
        started,
    } = form;
    let caller = use_context::<Caller>();
    let new_run = move || typed.with(runs::new_run);
    let closed = {
        let closed = act::closed(sending);

        move || closed() || new_run().is_none()
    };

    let press = {
        let closed = closed.clone();

        move |_: &()| {
            let (Some(caller), Some(run)) = (caller.as_ref(), untracked(new_run)) else {
                return;
            };

            if untracked(&closed) {
                return;
            }

            started.set(Some(run.clone()));
            caller.call(sending, None, move |api| async move {
                api.runs().start(run).await.map(|_| Sending::Sent)
            });
        }
    };

    view()
        .test_id("start")
        .max_w(px(640.0))
        .gap(px(18.0))
        .child(look::title("New run"))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(18.0))
                .child(
                    repository(typed, another, sending)
                        .basis(px(240.0))
                        .flex_grow(1.0),
                )
                .child(
                    labelled(
                        "Issue or short name",
                        look::field()
                            .label("Issue or short name")
                            .placeholder("#12")
                            .value(move || typed.with(|typed| typed.subject.clone()))
                            .on_change(move |words: &str| {
                                typing(typed, sending, |typed| typed.subject = words.to_owned());
                            }),
                    )
                    .basis(px(160.0))
                    .flex_grow(1.0),
                ),
        )
        .child(labelled(
            "Title",
            look::field()
                .label("Title")
                .placeholder("Leave it empty to call the run by its issue or short name")
                .value(move || typed.with(|typed| typed.title.clone().unwrap_or_default()))
                .on_change(move |words: &str| {
                    typing(typed, sending, |typed| typed.title = Some(words.to_owned()));
                }),
        ))
        .child(workflow(typed, sending))
        .child(labelled(
            "What to do",
            look::area()
                .label("What to do")
                .placeholder("Leave it empty to take the issue as it is")
                .value(move || typed.with(|typed| typed.brief.clone()))
                .on_change(move |words: &str| {
                    typing(typed, sending, |typed| typed.brief = words.to_owned());
                }),
        ))
        .child(
            view().flex_row().child(
                look::action(
                    |theme| theme.working,
                    None,
                    move || match sending.get() {
                        Sending::Not => "Start the run",
                        Sending::Going => "Starting the run…",
                        Sending::Sent => "The run is started",
                    },
                )
                .disabled(closed)
                .on_press(press),
            ),
        )
}

/// Changes what is typed with `edit`: a run started before is another one, which takes a press again.
fn typing(typed: Signal<NewRun>, sending: Signal<Sending>, edit: impl FnOnce(&mut NewRun)) {
    typed.update(edit);

    if untracked(move || sending.get()) == Sending::Sent {
        sending.set(Sending::Not);
    }
}

/// `child` below its name, `label`, in bold.
fn labelled(label: &'static str, child: impl IntoElement) -> View {
    view()
        .gap(px(6.0))
        .child(text(label).font_weight(FontWeight::BOLD))
        .child(child)
}

/// The repository: one of the runs known, or another one, which the user writes. With no run, there is only the
/// field, which stays once the user writes in it, when a run comes meanwhile.
fn repository(typed: Signal<NewRun>, another: Signal<bool>, sending: Signal<Sending>) -> View {
    let known = computed(|| {
        let repos = runs::repositories(&store::runs());

        repos.into_iter().map(|repo| repo.name).collect::<Vec<_>>()
    });
    let items = move || {
        let mut items: Vec<SelectItem> = known
            .get()
            .into_iter()
            .map(|repo| SelectItem::new(repo.clone(), repo))
            .collect();

        items.push(SelectItem::new(ANOTHER, "Another repository"));
        items
    };
    let chosen = move || {
        let repo = typed.with(|typed| typed.repo.clone());

        SelectValue::Controlled(match another.get() {
            true => Some(ANOTHER.into()),
            false => (!repo.is_empty()).then(|| repo.into()),
        })
    };
    let written = move || another.get() || known.with(Vec::is_empty);

    view()
        .gap(px(8.0))
        .child(labelled(
            "Repository",
            when(
                move || !known.with(Vec::is_empty),
                move || {
                    look::choice(move || match another.get() {
                        true => "Another repository".to_owned(),
                        false => typed.with(|typed| match typed.repo.as_str() {
                            "" => "Choose a repository".to_owned(),
                            repo => repo.to_owned(),
                        }),
                    })
                    .accessibility_label("Repository")
                    .placeholder("Choose a repository")
                    .items(items)
                    .value(chosen)
                    .on_change(move |value: &Option<SharedString>| {
                        let Some(value) = value else {
                            return;
                        };
                        let written = value.as_ref() == ANOTHER;

                        another.set(written);
                        typing(typed, sending, |typed| {
                            typed.repo = match written {
                                true => String::new(),
                                false => value.to_string(),
                            };
                        });
                    })
                },
            ),
        ))
        .child(when(written, move || {
            look::field()
                .label(move || match known.with(Vec::is_empty) {
                    true => "Repository",
                    false => "Another repository",
                })
                .placeholder("owner/name")
                .value(move || typed.with(|typed| typed.repo.clone()))
                .on_change(move |words: &str| {
                    another.set(true);
                    typing(typed, sending, |typed| typed.repo = words.to_owned());
                })
        }))
}

/// The workflows that flow lists, each an option, and below, what the one chosen is for. A workflow that flow refuses
/// takes no press, and says why.
fn workflow(typed: Signal<NewRun>, sending: Signal<Sending>) -> View {
    view()
        .gap(px(6.0))
        .child(text("Workflow").font_weight(FontWeight::BOLD))
        .child(listed(move |workflows| options(workflows, typed, sending)).gap(px(8.0)))
}

/// `workflows`, each an option, then what the one chosen is for, and why flow refuses each one it refuses.
fn options(
    workflows: Vec<WorkflowSummary>,
    typed: Signal<NewRun>,
    sending: Signal<Sending>,
) -> View {
    let quiet = colour(|theme| theme.quiet);
    let about = {
        let workflows = workflows.clone();

        move || {
            typed.with(|typed| {
                workflows
                    .iter()
                    .find(|workflow| workflow.name == typed.workflow)
                    .and_then(|workflow| workflow.description.clone())
            })
        }
    };
    let refused: Vec<(String, String)> = workflows
        .iter()
        .filter_map(|workflow| Some((workflow.name.clone(), workflow.refused.clone()?)))
        .collect();

    view()
        .gap(px(8.0))
        .child(
            radio_group()
                .accessibility_label("Workflow")
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .children(workflows.into_iter().map(move |workflow| {
                    let name = workflow.name;
                    let checked = name.clone();

                    look::option(
                        name.clone(),
                        |theme| theme.working,
                        move || typed.with(|typed| typed.workflow == checked),
                    )
                    .disabled(workflow.refused.is_some())
                    .on_change(move |_: &bool| {
                        typing(typed, sending, |typed| typed.workflow = name.clone());
                    })
                })),
        )
        .child(dynamic(move || {
            about().map(|about| text(about).text_color(quiet))
        }))
        .children(
            refused.into_iter().map(move |(name, why)| {
                text(format!("flow refuses {name}: {why}")).text_color(quiet)
            }),
        )
}

#[cfg(test)]
mod tests;
