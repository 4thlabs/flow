import { getWorkflowsListQueryOptions, getWorkflowsShowQueryOptions } from "#libs/api";

/** The reads of the workflows: the list, and one as its files are now. */
export const workflowsQueries = {
  list: () => getWorkflowsListQueryOptions(),
  show: (workflow: string) => getWorkflowsShowQueryOptions(workflow),
};
