import { Link } from "@tanstack/react-router";
import type { WorkflowSummary } from "#libs/api";
import { Badge } from "#modules/common/ui/badge.tsx";
import { Card, CardDescription, CardHeader, CardTitle } from "#modules/common/ui/card.tsx";
import { m } from "#paraglide/messages.js";

/** The workflows, each with what it is for, or why flow refuses it. Each one leads to its drawing. */
export function WorkflowCards({ workflows }: { workflows: WorkflowSummary[] }) {
  if (workflows.length === 0) {
    return <p className="text-muted-foreground">{m.workflows_list_empty()}</p>;
  }

  return (
    <ul className="grid gap-4 sm:grid-cols-2">
      {workflows.map(workflow => (
        <li key={workflow.name}>
          <Link to="/workflows/$workflow" params={{ workflow: workflow.name }} className="block">
            <Card className="transition-colors hover:bg-accent">
              <CardHeader>
                <CardTitle className="flex items-center gap-2">
                  {workflow.name}
                  {workflow.refused == null ? null : <Badge variant="destructive">{m.workflows_list_refused()}</Badge>}
                </CardTitle>
                <CardDescription className="whitespace-pre-wrap">
                  {workflow.refused ?? workflow.description}
                </CardDescription>
              </CardHeader>
            </Card>
          </Link>
        </li>
      ))}
    </ul>
  );
}
