import { cleanup } from "@testing-library/react";
import { afterAll, afterEach, beforeAll } from "vitest";
import { network } from "#mock/network.ts";

// A call no handler answers fails its test: a page would show it as a failed read, and its test would pass.
beforeAll(() => network.listen({ onUnhandledFrame: "error" }));

afterEach(() => {
  cleanup();
  network.resetHandlers();
});

afterAll(() => network.close());
