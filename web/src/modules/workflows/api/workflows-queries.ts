import { getWorkflowsListQueryOptions, getWorkflowsShowQueryOptions } from "#libs/api";

/** The reads of the workflows: the list, and one as its files are now. */
export const workflowsQueries = {
  list: () => getWorkflowsListQueryOptions(),
  // orval writes the name into the path as it is: a `#`, a `?` or a `%` of a folder would cut it.
  show: (workflow: string) => getWorkflowsShowQueryOptions(encodeURIComponent(workflow)),
};
