import type { WorkflowDetail, WorkflowState } from "#libs/api";

/** What the page shows beside the drawing: a state, or a task that a task asks. */
export type Selection = { kind: "state"; name: string } | { kind: "task"; name: string };

/** A state whose task asks a task, and the most times in one of its turns. */
export type Asker = { state: WorkflowState; times: number };

/** The states whose task asks `task`, in the order of the states. */
export function askersOf(workflow: WorkflowDetail, task: string): Asker[] {
  return workflow.states.flatMap(state => {
    const asks = workflow.tasks.find(candidate => candidate.name === state.task)?.asks ?? [];
    const ask = asks.find(candidate => candidate.task === task);

    return ask === undefined ? [] : [{ state, times: ask.times }];
  });
}

/** Whether a task of `workflow` asks `task`. */
export function isAsked(workflow: WorkflowDetail, task: string): boolean {
  return workflow.tasks.some(candidate => candidate.asks.some(ask => ask.task === task));
}
