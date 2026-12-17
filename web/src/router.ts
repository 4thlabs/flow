import type { QueryClient } from "@tanstack/react-query";
import { createRouter, type RouterHistory } from "@tanstack/react-router";
import { routeTree } from "#routeTree.gen.ts";

/** What every route reads: the page's query client. */
export type RouterContext = { queryClient: QueryClient };

/**
 * The router of the page, on the routes of `src/routes/`, which hands `context` to every route, on the browser's
 * history unless `history` is given. `createPage` creates it.
 */
export function createPageRouter(context: RouterContext, history?: RouterHistory) {
  return createRouter({
    routeTree,
    context,
    ...(history ? { history } : {}),
    // A link hovered or focused loads its page's code ahead, and what its loader reads. Query alone decides whether
    // that is fresh: the router keeps no copy of its own.
    defaultPreload: "intent",
    defaultPreloadStaleTime: 0,
  });
}

declare module "@tanstack/react-router" {
  interface Register {
    router: ReturnType<typeof createPageRouter>;
  }
}
