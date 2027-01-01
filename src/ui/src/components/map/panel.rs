//! What a press on a station shows of its state: its task and its agent, its ways out with their whole guards, and the
//! tasks that its task may ask.

use flow_api::{WorkflowDetail, WorkflowState};
use nsh_core::prelude::*;

use crate::look;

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
                    .child(look::name(way.id.clone()))
                    .child(look::aside(format!("to {}", way.to))),
            )
            .child(look::code(
                way.guard.clone().unwrap_or_else(|| "otherwise".to_owned()),
            ))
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
                        .child(look::name(ask.task.clone()))
                        .child(look::aside(format!("×{}", ask.times))),
                )
                .children(about.map(look::aside))
        });
    let runs = agent.map(|agent| {
        view()
            .gap(px(2.0))
            .child(look::plain(format!(
                "{}, {}, {}",
                agent.cli, agent.model, agent.effort
            )))
            .child(look::aside(if agent.stateless {
                "A new conversation for each task"
            } else {
                "One conversation for all its tasks of the run"
            }))
    });

    look::floating(look::panel())
        .test_id("panel")
        .max_w(px(380.0))
        .child(
            view()
                .gap(px(4.0))
                .child(look::heading(state.name.clone()))
                .child(look::aside(does))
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
            .gap(px(look::NAMED))
            .child(look::section(title.to_owned()))
            .children(items)
    })
}
