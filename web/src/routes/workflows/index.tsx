import { useQuery } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { QueryFailed, QueryPending } from "#modules/common/components/query-state.tsx";
import { workflowsQueries } from "#modules/workflows/api/workflows-queries.ts";
import { WorkflowCards } from "#modules/workflows/components/workflow-cards.tsx";
import { m } from "#paraglide/messages.js";

/** `/workflows`: every workflow, with what it is for. */
function WorkflowsPage() {
  const workflows = useQuery(workflowsQueries.list());

  return (
    <section className="mx-auto flex w-full max-w-4xl flex-col gap-4 p-6">
      <div>
        <h1 className="text-2xl font-semibold">{m.workflows_list_title()}</h1>
        <p className="text-muted-foreground">{m.workflows_list_description()}</p>
      </div>
      {workflows.isPending ? <QueryPending /> : null}
      {workflows.isError ? <QueryFailed error={workflows.error} /> : null}
      {workflows.isSuccess ? <WorkflowCards workflows={workflows.data} /> : null}
    </section>
  );
}

export const Route = createFileRoute("/workflows/")({
  loader: ({ context }) => context.queryClient.prefetchQuery(workflowsQueries.list()),
  component: WorkflowsPage,
});
