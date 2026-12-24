import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { getWorkflowsListMockHandler } from "#libs/api/mock";
import { network } from "#mock/network.ts";
import { renderAt } from "#mock/page.tsx";

describe("/workflows", () => {
  it("lists each workflow with what it is for and its figures, and why flow refuses one", async () => {
    network.use(
      getWorkflowsListMockHandler([
        {
          name: "fast",
          description: "For a small change.",
          figures: { states: 5, agents: 1, asked: 2 },
        },
        { name: "broken", refused: "workflow.toml:1:1: missing field `first`" },
      ]),
    );

    renderAt("/");

    expect(await screen.findByRole("link", { name: /fast/ })).toHaveProperty(
      "href",
      "http://localhost:3000/workflows/fast",
    );

    expect(screen.getByText("For a small change.")).toBeTruthy();

    const fast = within(screen.getByRole("link", { name: /fast/ }));

    expect(fast.getAllByRole("listitem").map(figure => figure.textContent)).toEqual([
      "5 states",
      "1 agent",
      "2 tasks asked",
    ]);

    const broken = within(screen.getByRole("link", { name: /broken/ }));

    expect(broken.getByText("flow refuses it")).toBeTruthy();
    expect(broken.getByText("workflow.toml:1:1: missing field `first`")).toBeTruthy();
    expect(broken.queryAllByRole("listitem")).toEqual([]);
  });
});
