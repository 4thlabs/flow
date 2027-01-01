import type { WorkflowDetail } from "#libs/api";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "#modules/common/ui/card.tsx";
import { AgentLines } from "#modules/workflows/components/agent-lines.tsx";
import { SelectButton } from "#modules/workflows/components/select-button.tsx";
import { doneBy } from "#modules/workflows/helpers/done-by.ts";
import type { Selection } from "#modules/workflows/helpers/selection.ts";
import { m } from "#paraglide/messages.js";

type StatePanelProps = {
  workflow: WorkflowDetail;
  /** The state it shows. */
  name: string;
  /** Called with the task asked that the user clicked. */
  onSelect: (selection: Selection) => void;
};

/**
 * What the drawing cuts of a state, a card for each: the state with its task and its agent, the ways out, in the order
 * they are tried, with their whole guards, and the tasks that its task may ask. Nothing for a state the workflow does
 * not have.
 */
export function StatePanel({ workflow, name, onSelect }: StatePanelProps) {
  const state = workflow.states.find(candidate => candidate.name === name);

  if (state === undefined) {
    return null;
  }

  const task = workflow.tasks.find(candidate => candidate.name === state.task);
  const asks = task?.asks ?? [];

  return (
    <>
      <Card size="sm">
        <CardHeader>
          <CardTitle>{m.workflows_panel_title({ state: state.name })}</CardTitle>
          <CardDescription>
            {state.task == null
              ? m.workflows_panel_ends()
              : `${m.workflows_state_task({ task: state.task })} · ${doneBy(state.agent)}`}
          </CardDescription>
        </CardHeader>
        {state.agent == null ? null : (
          <CardContent>
            <AgentLines workflow={workflow} agent={state.agent} />
          </CardContent>
        )}
      </Card>
      {state.next.length === 0 ? null : (
        <Card size="sm">
          <CardHeader>
            <CardTitle>{m.workflows_panel_next()}</CardTitle>
          </CardHeader>
          <CardContent>
            <ol className="flex flex-col gap-2">
              {state.next.map(transition => (
                <li key={transition.id} className="flex flex-col gap-0.5">
                  <span>
                    <span className="font-semibold">{transition.id}</span>{" "}
                    <span className="text-muted-foreground">{m.workflows_panel_to({ state: transition.to })}</span>
                  </span>
                  <code className="font-mono text-xs break-words whitespace-pre-wrap">
                    {transition.if ?? m.workflows_panel_otherwise()}
                  </code>
                </li>
              ))}
            </ol>
          </CardContent>
        </Card>
      )}
      {asks.length === 0 ? null : (
        <Card size="sm">
          <CardHeader>
            <CardTitle>{m.workflows_panel_asks()}</CardTitle>
          </CardHeader>
          <CardContent>
            <ul aria-label={m.workflows_panel_asks()} className="flex flex-col gap-2">
              {asks.map(ask => {
                const about = workflow.tasks.find(candidate => candidate.name === ask.task)?.about;

                return (
                  <li key={ask.task} className="flex flex-col gap-0.5">
                    <span>
                      <SelectButton onClick={() => onSelect({ kind: "task", name: ask.task })}>{ask.task}</SelectButton>{" "}
                      <span
                        title={m.workflows_question_title({ task: ask.task, times: ask.times })}
                        className="font-semibold text-graph-question"
                      >
                        {m.workflows_question_times({ times: ask.times })}
                      </span>
                    </span>
                    {about == null ? null : <span className="text-muted-foreground">{about}</span>}
                  </li>
                );
              })}
            </ul>
          </CardContent>
        </Card>
      )}
    </>
  );
}
