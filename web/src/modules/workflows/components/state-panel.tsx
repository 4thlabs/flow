import type { WorkflowDetail } from "#libs/api";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "#modules/common/ui/card.tsx";
import { m } from "#paraglide/messages.js";

type StatePanelProps = {
  workflow: WorkflowDetail;
  /** The state whose ways out it shows. */
  selected: string;
};

/**
 * What the drawing cuts: the ways out of the selected state, in the order they are tried, with their whole guards, and
 * the names that the guards use.
 */
export function StatePanel({ workflow, selected }: StatePanelProps) {
  const state = workflow.states.find(candidate => candidate.name === selected);

  return (
    <div className="flex flex-col gap-4">
      {state === undefined ? null : (
        <Card size="sm">
          <CardHeader>
            <CardTitle>{m.workflows_panel_title({ state: state.name })}</CardTitle>
            <CardDescription>
              {state.task == null
                ? m.workflows_panel_ends()
                : `${m.workflows_state_task({ task: state.task })} · ${m.workflows_state_agent({ agent: state.agent ?? "" })}`}
            </CardDescription>
          </CardHeader>
          {state.next.length === 0 ? null : (
            <CardContent>
              <h3 className="mb-2 text-xs font-medium text-muted-foreground">{m.workflows_panel_next()}</h3>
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
          )}
        </Card>
      )}
      <Card size="sm">
        <CardHeader>
          <CardTitle>{m.workflows_panel_lets()}</CardTitle>
        </CardHeader>
        <CardContent>
          {workflow.lets.length === 0 ? (
            <p className="text-muted-foreground">{m.workflows_panel_no_lets()}</p>
          ) : (
            <dl className="flex flex-col gap-2">
              {workflow.lets.map(named => (
                <div key={named.name}>
                  <dt className="font-semibold">{named.name}</dt>
                  <dd>
                    <code className="font-mono text-xs break-words whitespace-pre-wrap">{named.expression}</code>
                  </dd>
                </div>
              ))}
            </dl>
          )}
        </CardContent>
      </Card>
    </div>
  );
}
