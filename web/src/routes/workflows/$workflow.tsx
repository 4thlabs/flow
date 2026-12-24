import { useQuery } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { cn } from "cn";
import type { WorkflowDetail } from "#libs/api";
import { QueryFailed, QueryPending } from "#modules/common/components/query-state.tsx";
import { workflowsQueries } from "#modules/workflows/api/workflows-queries.ts";
import { NamesCard } from "#modules/workflows/components/names-card.tsx";
import { StatePanel } from "#modules/workflows/components/state-panel.tsx";
import { TaskPanel } from "#modules/workflows/components/task-panel.tsx";
import { WorkflowGraph } from "#modules/workflows/components/workflow-graph.tsx";
import type { Selection } from "#modules/workflows/helpers/selection.ts";

/**
 * What `/workflows/:workflow` reads in its query: the state or the task asked that it shows, one at a time, the first
 * state unless given.
 */
type WorkflowSearch = { state?: string; task?: string };

/** The search of the page, from the URL, which may hold anything: a task wins over a state. */
function validateSearch(search: Record<string, unknown>): WorkflowSearch {
  if (typeof search.task === "string") {
    return { task: search.task };
  }

  return typeof search.state === "string" ? { state: search.state } : {};
}

/**
 * The drawing of `workflow`, and what it cuts beside it. On a wide screen, they share the height that the head leaves,
 * and the panel scrolls on its own; on a narrower one, the drawing takes most of the screen, and the panel follows.
 */
function WorkflowView({ workflow }: { workflow: WorkflowDetail }) {
  const navigate = Route.useNavigate();
  const search = Route.useSearch();

  const selected: Selection =
    search.task === undefined
      ? { kind: "state", name: search.state ?? workflow.first }
      : { kind: "task", name: search.task };

  const select = (selection: Selection) =>
    void navigate({
      search: selection.kind === "state" ? { state: selection.name } : { task: selection.name },
      replace: true,
    });

  return (
    <div className="flex flex-1 flex-col lg:min-h-0 lg:flex-row">
      {/* Below md, the bar of the sidebar's sheet takes the top of the screen. */}
      <div className="h-[calc(75svh-2.25rem)] min-w-0 md:h-[75svh] lg:h-auto lg:flex-1">
        <WorkflowGraph workflow={workflow} selected={selected} onSelect={select} />
      </div>
      <aside className="w-full border-t p-4 lg:w-96 lg:shrink-0 lg:overflow-y-auto lg:border-t-0 lg:border-l">
        <div className="flex flex-col gap-4">
          {selected.kind === "state" ? (
            <StatePanel workflow={workflow} name={selected.name} onSelect={select} />
          ) : (
            <TaskPanel workflow={workflow} name={selected.name} onSelect={select} />
          )}
          <NamesCard workflow={workflow} />
        </div>
      </aside>
    </div>
  );
}

/** `/workflows/:workflow`: a workflow as its files are now. */
function WorkflowPage() {
  const { workflow: name } = Route.useParams();
  const workflow = useQuery(workflowsQueries.show(name));

  return (
    // On a wide screen, the page of a drawing takes the height of the screen, no more: the drawing is its subject. A
    // read that is pending or failed keeps the height of its text, as a refusal of many lines must be read whole.
    <section className={cn("flex flex-1 flex-col", workflow.isSuccess && "lg:h-svh lg:flex-none lg:overflow-hidden")}>
      <div className="shrink-0 border-b px-6 py-2">
        <h1 className="text-xl font-semibold">{name}</h1>
        {workflow.isSuccess ? (
          <p title={workflow.data.description} className="line-clamp-2 text-sm text-muted-foreground">
            {workflow.data.description}
          </p>
        ) : null}
      </div>
      {workflow.isPending ? <QueryPending /> : null}
      {workflow.isError ? <QueryFailed error={workflow.error} /> : null}
      {workflow.isSuccess ? <WorkflowView workflow={workflow.data} /> : null}
    </section>
  );
}

export const Route = createFileRoute("/workflows/$workflow")({
  validateSearch,
  loader: ({ context, params }) => context.queryClient.prefetchQuery(workflowsQueries.show(params.workflow)),
  component: WorkflowPage,
});
