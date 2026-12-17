import { useQuery } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import type { WorkflowDetail } from "#libs/api";
import { QueryFailed, QueryPending } from "#modules/common/components/query-state.tsx";
import { workflowsQueries } from "#modules/workflows/api/workflows-queries.ts";
import { StatePanel } from "#modules/workflows/components/state-panel.tsx";
import { WorkflowGraph } from "#modules/workflows/components/workflow-graph.tsx";

/** What `/workflows/:workflow` reads in its query: the state whose ways out it shows, the first one unless given. */
type WorkflowSearch = { state?: string };

/** The search of the page, from the URL, which may hold anything. */
function validateSearch(search: Record<string, unknown>): WorkflowSearch {
  return typeof search.state === "string" ? { state: search.state } : {};
}

/** The drawing of `workflow`, and what it cuts beside it. */
function WorkflowView({ workflow }: { workflow: WorkflowDetail }) {
  const navigate = Route.useNavigate();
  const search = Route.useSearch();
  const selected = search.state ?? workflow.first;
  const select = (state: string) => void navigate({ search: { state }, replace: true });

  return (
    <div className="flex flex-1 flex-col lg:flex-row">
      <div className="h-[70svh] min-h-96 flex-1 lg:h-auto">
        <WorkflowGraph workflow={workflow} selected={selected} onSelect={select} />
      </div>
      <aside className="w-full overflow-y-auto border-t p-4 lg:w-96 lg:border-t-0 lg:border-l">
        <StatePanel workflow={workflow} selected={selected} />
      </aside>
    </div>
  );
}

/** `/workflows/:workflow`: a workflow as its files are now. */
function WorkflowPage() {
  const { workflow: name } = Route.useParams();
  const workflow = useQuery(workflowsQueries.show(name));

  return (
    <section className="flex flex-1 flex-col">
      <div className="border-b px-6 py-4">
        <h1 className="text-2xl font-bold">{name}</h1>
        {workflow.isSuccess ? <p className="text-muted-foreground">{workflow.data.description}</p> : null}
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
