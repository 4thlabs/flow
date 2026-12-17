import { QueryClient } from "@tanstack/react-query";
import { ApiError } from "./api-fetch.ts";

/** How many times a query that failed on the server's side is asked again. */
const retries = 3;

/**
 * The page's query client. A read is fresh for 15 seconds: a workflow is read again as the page comes back to it, so
 * that a change of its files shows.
 */
export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: { retry: shouldRetry, staleTime: 15_000 },
    },
  });
}

/** An error below 500 answers the same when asked again: a missing workflow, one that flow refuses. */
function shouldRetry(failures: number, error: Error): boolean {
  if (error instanceof ApiError && error.status < 500) {
    return false;
  }

  return failures < retries;
}
