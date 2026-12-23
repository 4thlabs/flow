import type { WorkflowDetail } from "#libs/api";
import { Card, CardContent, CardHeader, CardTitle } from "#modules/common/ui/card.tsx";
import { m } from "#paraglide/messages.js";

/** The names that the guards and the prompts use, with their expressions. */
export function NamesCard({ workflow }: { workflow: WorkflowDetail }) {
  return (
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
  );
}
