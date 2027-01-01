import type { WorkflowDetail } from "#libs/api";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "#modules/common/ui/card.tsx";
import { AgentLines } from "#modules/workflows/components/agent-lines.tsx";
import { SelectButton } from "#modules/workflows/components/select-button.tsx";
import { doneBy } from "#modules/workflows/helpers/done-by.ts";
import { askersOf, isAsked, type Selection } from "#modules/workflows/helpers/selection.ts";
import { m } from "#paraglide/messages.js";

type TaskPanelProps = {
  workflow: WorkflowDetail;
  /** The task asked it shows. */
  name: string;
  /** Called with the state that the user clicked. */
  onSelect: (selection: Selection) => void;
};

/**
 * What the drawing cuts of a task asked, a card for each: the task with what it is for and its agent, the states whose
 * task asks it and how many times, and the states whose task it is too. Nothing for a task that no task asks.
 */
export function TaskPanel({ workflow, name, onSelect }: TaskPanelProps) {
  const task = workflow.tasks.find(candidate => candidate.name === name);

  if (task === undefined || !isAsked(workflow, name)) {
    return null;
  }

  const askers = askersOf(workflow, name);
  const doing = workflow.states.filter(state => state.task === name);
  const select = (state: string) => () => onSelect({ kind: "state", name: state });

  return (
    <>
      <Card size="sm">
        <CardHeader>
          <CardTitle className="flex items-center gap-2">
            {m.workflows_task_title({ task: task.name })}
            <span className="rounded-sm border border-dashed border-graph-question px-1 text-xs font-normal text-graph-question">
              {m.workflows_asked_tag()}
            </span>
          </CardTitle>
          <CardDescription>{doneBy(task.agent)}</CardDescription>
        </CardHeader>
        {task.about == null ? null : (
          <CardContent>
            <p>{task.about}</p>
          </CardContent>
        )}
        {task.agent == null ? null : (
          <CardContent>
            <AgentLines workflow={workflow} agent={task.agent} />
          </CardContent>
        )}
      </Card>
      {askers.length === 0 ? null : (
        <Card size="sm">
          <CardHeader>
            <CardTitle>{m.workflows_task_asked_by()}</CardTitle>
          </CardHeader>
          <CardContent>
            <ul aria-label={m.workflows_task_asked_by()} className="flex flex-col gap-2">
              {askers.map(({ state, times }) => (
                <li key={state.name}>
                  <SelectButton onClick={select(state.name)}>{state.name}</SelectButton>{" "}
                  <span className="text-muted-foreground">{m.workflows_state_task({ task: state.task ?? "" })}</span>{" "}
                  <span
                    title={m.workflows_question_title({ task: name, times })}
                    className="font-semibold text-graph-question"
                  >
                    {m.workflows_question_times({ times })}
                  </span>
                </li>
              ))}
            </ul>
          </CardContent>
        </Card>
      )}
      {doing.length === 0 ? null : (
        <Card size="sm">
          <CardHeader>
            <CardTitle>{m.workflows_task_also({ count: doing.length })}</CardTitle>
          </CardHeader>
          <CardContent>
            <ul aria-label={m.workflows_task_also({ count: doing.length })} className="flex flex-col gap-2">
              {doing.map(state => (
                <li key={state.name}>
                  <SelectButton onClick={select(state.name)}>{state.name}</SelectButton>
                </li>
              ))}
            </ul>
          </CardContent>
        </Card>
      )}
    </>
  );
}
