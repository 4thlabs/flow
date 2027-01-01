//! What a press on a station shows of its state: its task and its agent, its ways out with their whole guards, and the
//! tasks that its task may ask.

use flow_api::{WorkflowDetail, WorkflowState};
use nsh_core::element::FONT_MONO;
use nsh_core::prelude::*;

use crate::theme::colour;

/// The state `state` of `workflow`: its name; its task and its agent, with how the agent runs, or that flow
/// does it, or that it ends the run;
/// its ways out, in the order they are tried, each with its guard whole, or `otherwise`; and the tasks that its task
/// may ask, with how many times and what each is for.
pub(super) fn panel(workflow: &WorkflowDetail, state: &WorkflowState) -> View {
    let task = workflow
        .tasks
        .iter()
        .find(|task| Some(&task.name) == state.task.as_ref());
    let agent = workflow
        .agents
        .iter()
        .find(|agent| Some(&agent.name) == state.agent.as_ref());
    let does = match (&state.task, &state.agent) {
        (Some(task), Some(agent)) => format!("Task {task}, agent {agent}"),
        (Some(task), None) => format!("Task {task}, done by flow"),
        (None, _) => "A run ends here.".to_owned(),
    };

    let ways = state.next.iter().map(|way| {
        view()
            .gap(px(2.0))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(text(way.id.clone()).font_weight(FontWeight::BOLD))
                    .child(quiet(format!("to {}", way.to))),
            )
            .child(
                text(way.guard.clone().unwrap_or_else(|| "otherwise".to_owned()))
                    .font_family(|| {
                        let family = tokens().font(FONT_MONO).map(ToString::to_string);

                        SharedString::from(family.unwrap_or_else(|| "monospace".to_owned()))
                    })
                    .text_size(px(13.0)),
            )
    });
    let asks = task
        .map_or(&[][..], |task| task.asks.as_slice())
        .iter()
        .map(|ask| {
            let times = if ask.times == 1 {
                format!("{} may be asked once in one turn", ask.task)
            } else {
                format!("{} may be asked {} times in one turn", ask.task, ask.times)
            };
            let about = workflow
                .tasks
                .iter()
                .find(|asked| asked.name == ask.task)
                .and_then(|asked| asked.about.clone());

            view()
                .gap(px(2.0))
                .child(
                    view()
                        .flex_row()
                        .gap(px(6.0))
                        .label(times)
                        .child(text(ask.task.clone()).font_weight(FontWeight::BOLD))
                        .child(quiet(format!("×{}", ask.times))),
                )
                .children(about.map(quiet))
        });
    let runs = agent.map(|agent| {
        view()
            .gap(px(2.0))
            .child(text(format!(
                "{}, {}, {}",
                agent.cli, agent.model, agent.effort
            )))
            .child(quiet(if agent.stateless {
                "A new conversation for each task"
            } else {
                "One conversation for all its tasks of the run"
            }))
    });

    view()
        .test_id("panel")
        .max_w(px(380.0))
        .p(px(16.0))
        .gap(px(14.0))
        .rounded(px(12.0))
        .bg(colour(|theme| theme.panel))
        .text_color(colour(|theme| theme.text))
        .text_size(px(15.0))
        .child(
            view()
                .gap(px(4.0))
                .child(
                    text(state.name.clone())
                        .text_size(px(18.0))
                        .font_weight(FontWeight::EXTRA_BOLD),
                )
                .child(quiet(does))
                .children(runs),
        )
        .children(part("Ways out, in the order they are tried", ways))
        .children(part("Asks, in one of its turns", asks))
}

/// `title` over `items`, or nothing when there are none.
fn part(title: &str, items: impl Iterator<Item = View>) -> Option<View> {
    let items: Vec<_> = items.collect();

    (!items.is_empty()).then(|| {
        view()
            .gap(px(8.0))
            .child(quiet(title.to_owned()).font_weight(FontWeight::BOLD))
            .children(items)
    })
}

/// `words` in `quiet`.
fn quiet(words: impl Into<SharedString>) -> Text {
    text(words.into()).text_color(colour(|theme| theme.quiet))
}
