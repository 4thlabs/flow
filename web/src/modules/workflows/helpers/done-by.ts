import { m } from "#paraglide/messages.js";

/** Who does a task: the agent named `agent`, or flow itself when the task has none. */
export function doneBy(agent: string | null | undefined): string {
  return agent == null ? m.workflows_state_flow() : m.workflows_state_agent({ agent });
}
