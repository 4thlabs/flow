import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { getWorkflowsListMockHandler } from "#libs/api/mock";
import { network } from "#mock/network.ts";
import { renderAt } from "#mock/page.tsx";

describe("/workflows", () => {
  it("lists each workflow with what it is for, and why flow refuses one", async () => {
    network.use(
      getWorkflowsListMockHandler([
        { name: "fast", description: "For a small change." },
        { name: "broken", refused: "workflow.toml:1:1: missing field `first`" },
      ]),
    );

    renderAt("/");

    expect(await screen.findByRole("link", { name: /fast/ })).toHaveProperty(
      "href",
      "http://localhost:3000/workflows/fast",
    );

    expect(screen.getByText("For a small change.")).toBeTruthy();
    expect(screen.getByText("flow refuses it")).toBeTruthy();
    expect(screen.getByText("workflow.toml:1:1: missing field `first`")).toBeTruthy();
  });
});
