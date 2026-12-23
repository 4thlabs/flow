import type { WorkflowDetail } from "#libs/api";
import { m } from "#paraglide/messages.js";

/** The agent named `agent`, as its file writes it: its program, model and effort, and whether it keeps its conversation. */
export function AgentLines({ workflow, agent }: { workflow: WorkflowDetail; agent: string }) {
  const found = workflow.agents.find(candidate => candidate.name === agent);

  if (found === undefined) {
    return null;
  }

  return (
    <div className="flex flex-col gap-0.5">
      <span>{m.workflows_agent_runs({ cli: found.cli, model: found.model, effort: found.effort })}</span>
      <span className="text-muted-foreground">
        {found.stateless ? m.workflows_agent_stateless() : m.workflows_agent_stateful()}
      </span>
    </div>
  );
}
