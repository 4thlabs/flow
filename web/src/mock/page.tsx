import { QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, RouterProvider } from "@tanstack/react-router";
import { render } from "@testing-library/react";
import { createPage } from "#page.ts";

/** Renders the whole page at `path`, on a history in memory, with its own query client. */
export function renderAt(path: string) {
  const { queryClient, router } = createPage(createMemoryHistory({ initialEntries: [path] }));

  const view = render(
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );

  return { ...view, router };
}
