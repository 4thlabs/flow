import { readFile, writeFile } from "node:fs/promises";
import { defineConfig } from "orval";

/**
 * Turns the type check off in the MSW handlers of `files`, the files orval wrote: orval 8.49 spreads a string enum in
 * them, which TypeScript 7 refuses (TS2698), and its `header` option can only write a JSDoc block.
 */
async function withoutTypeCheck(files: unknown): Promise<void> {
  const written = Array.isArray(files) ? files.filter(file => typeof file === "string") : [];

  for (const file of written.filter(path => path.endsWith(".msw.ts"))) {
    const code = await readFile(file, "utf8");

    if (!code.startsWith("// @ts-nocheck")) {
      await writeFile(file, `// @ts-nocheck\n${code}`);
    }
  }
}

export default defineConfig({
  flow: {
    // The document that the binary `openapi` of `flow-api` prints from `Page`, written here as docs/web.md says.
    input: "./openapi.json",
    output: {
      target: "./src/libs/api/generated.ts",
      client: "react-query",
      httpClient: "fetch",
      override: {
        mutator: { path: "./src/libs/api/api-fetch.ts", name: "apiFetch" },
        // The hooks' data is the body, which the mutator returns, not orval's `{ data, status, headers }`.
        fetch: { includeHttpResponseReturnType: false },
        // A key per path segment, `["api", "workflows", workflow]`, so that a prefix invalidates a whole area.
        query: { shouldSplitQueryKey: true },
      },
      // `generated.msw.ts`, beside: one MSW handler per operation, for the tests, through `#libs/api/mock`.
      mock: { generators: [{ type: "msw" }] },
    },
    hooks: { afterAllFilesWrite: withoutTypeCheck },
  },
});
