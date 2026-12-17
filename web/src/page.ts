import type { RouterHistory } from "@tanstack/react-router";
import { createQueryClient } from "#libs/api";
import { createPageRouter } from "#router.ts";

/**
 * Creates, once, what the page is built on: its query client and its router, on the browser's history unless
 * `history` is given, as a test's in memory. `main.tsx` calls it, and so do the tests.
 */
export function createPage(history?: RouterHistory) {
  const queryClient = createQueryClient();
  const router = createPageRouter({ queryClient }, history);

  return { queryClient, router };
}
