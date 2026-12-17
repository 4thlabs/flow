import type { Problem } from "./generated.ts";

/**
 * An error the server answered, its message the problem's detail, in English. Every error of the server is an
 * `application/problem+json` problem. A proxy that cannot reach the server answers with no problem, and the status
 * alone is the error.
 */
export class ApiError extends Error {
  readonly status: number;
  readonly problem: Problem | undefined;

  constructor(status: number, problem?: Problem) {
    super(problem?.detail ?? problem?.title ?? `the server answered ${status}`);
    this.name = "ApiError";
    this.status = status;
    this.problem = problem;
  }
}

/** The error of `response`, with its problem when it carries one: a body may be cut, and then it carries none. */
export async function readApiError(response: Response): Promise<ApiError> {
  if (!response.headers.get("Content-Type")?.startsWith("application/problem+json")) {
    return new ApiError(response.status);
  }

  try {
    return new ApiError(response.status, (await response.json()) as Problem);
  } catch {
    return new ApiError(response.status);
  }
}

/** The error type of orval's hooks, whatever the problem a route declares: every one is a `Problem`. */
export type ErrorType<_Body> = ApiError;

/**
 * Every request of the hooks orval writes, named in `orval.config.ts`, which is why it is a function. The page is
 * served on the server's own origin, and flow asks for no credential.
 */
export async function apiFetch<T>(url: string, init: RequestInit): Promise<T> {
  const response = await fetch(url, init);

  if (!response.ok) {
    throw await readApiError(response);
  }

  // A 204 or a 205 has no body: `null`, the JSON of an `Option` that is `None`.
  const empty = response.status === 204 || response.status === 205;

  return (empty ? null : await response.json()) as T;
}
