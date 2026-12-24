import { Link } from "@tanstack/react-router";
import { Workflow } from "lucide-react";
import type { WorkflowFigures, WorkflowSummary } from "#libs/api";
import { Badge } from "#modules/common/ui/badge.tsx";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "#modules/common/ui/card.tsx";
import { m } from "#paraglide/messages.js";

/**
 * The colours of the icons, taken in turn by the place of a card in the list: flow knows no workflow, and none has its
 * own colour.
 */
const icons = [
  "bg-chart-1/15 text-chart-1",
  "bg-chart-2/15 text-chart-2",
  "bg-chart-3/15 text-chart-3",
  "bg-chart-4/15 text-chart-4",
];

/** The workflows, each with what it is for, or why flow refuses it, and its figures. Each one leads to its drawing. */
export function WorkflowCards({ workflows }: { workflows: WorkflowSummary[] }) {
  if (workflows.length === 0) {
    return <p className="text-muted-foreground">{m.workflows_list_empty()}</p>;
  }

  return (
    // At least one column of the width there is, so that a narrow screen does not scroll sideways.
    <ul className="grid grid-cols-[repeat(auto-fill,minmax(min(18rem,100%),1fr))] gap-4">
      {workflows.map((workflow, index) => (
        <li key={workflow.name} className="min-w-0">
          <Link to="/workflows/$workflow" params={{ workflow: workflow.name }} className="block h-full">
            <Card className="h-full transition-colors hover:bg-accent">
              <CardHeader className="gap-2">
                <span
                  className={`flex size-10 items-center justify-center rounded-lg ${
                    workflow.refused == null ? icons[index % icons.length] : "bg-destructive/15 text-destructive"
                  }`}
                >
                  <Workflow aria-hidden className="size-5" />
                </span>
                <CardTitle className="flex flex-wrap items-center gap-2">
                  {workflow.name}
                  {workflow.refused == null ? null : (
                    // Solid: the variant's tint, dark:bg-destructive/20, leaves its red text under 4.5:1 on the card.
                    <Badge
                      variant="destructive"
                      className="bg-destructive text-destructive-foreground dark:bg-destructive"
                    >
                      {m.workflows_list_refused()}
                    </Badge>
                  )}
                </CardTitle>
                <CardDescription className="whitespace-pre-wrap wrap-anywhere">
                  {workflow.refused ?? workflow.description}
                </CardDescription>
              </CardHeader>
              {workflow.figures == null ? null : <Figures figures={workflow.figures} />}
            </Card>
          </Link>
        </li>
      ))}
    </ul>
  );
}

/** The numbers of a workflow, at the bottom of its card. */
function Figures({ figures }: { figures: WorkflowFigures }) {
  const all = [
    { count: figures.states, word: m.workflows_figures_states({ count: figures.states }) },
    { count: figures.agents, word: m.workflows_figures_agents({ count: figures.agents }) },
    { count: figures.asked, word: m.workflows_figures_asked({ count: figures.asked }) },
  ];

  return (
    <CardContent className="mt-auto">
      <ul className="flex flex-wrap gap-x-4 gap-y-1 text-muted-foreground">
        {all.map(({ count, word }) => (
          <li key={word}>
            <strong className="font-semibold text-foreground">{count}</strong> {word}
          </li>
        ))}
      </ul>
    </CardContent>
  );
}
