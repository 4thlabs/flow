import { fireEvent, screen, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { getWorkflowsShowMockHandler } from "#libs/api/mock";
import { network } from "#mock/network.ts";
import { renderAt } from "#mock/page.tsx";
import { asking, reviewed } from "#mock/workflows.ts";

describe("/workflows/:workflow", () => {
  it("draws each state, and gives the ways out of the first one in the order they are tried", async () => {
    network.use(getWorkflowsShowMockHandler(reviewed));
    renderAt("/workflows/reviewed");

    const panel = await screen.findByRole("complementary");

    expect(screen.getByText("Codes, then reviews.")).toBeTruthy();

    for (const state of ["Dev", "Review", "Fix", "End"]) {
      expect(screen.getAllByText(state).length).toBeGreaterThan(0);
    }

    expect(within(panel).getByText("Dev")).toBeTruthy();
    expect(within(panel).getByText("D1")).toBeTruthy();
    expect(within(panel).getByText("report.points.filter(p, p.severity == 'high')")).toBeTruthy();
  });

  it("gives the ways out of the state in the URL, with their guards", async () => {
    network.use(getWorkflowsShowMockHandler(reviewed));
    renderAt("/workflows/reviewed?state=Review");

    const panel = await screen.findByRole("complementary");
    const ways = within(panel).getAllByRole("listitem");

    expect(ways.map(way => way.textContent)).toEqual(["R1 to Endsize(highs) == 0", "R2 to Fixotherwise"]);
  });

  it("shows the ways out of a state the user clicks", async () => {
    network.use(getWorkflowsShowMockHandler(reviewed));

    const { router } = renderAt("/workflows/reviewed");
    const panel = await screen.findByRole("complementary");
    const graph = screen.getByTestId("rf__wrapper");

    fireEvent.click(within(graph).getByText("Fix"));

    expect(await within(panel).findByText("F1")).toBeTruthy();
    expect(router.state.location.search).toEqual({ state: "Fix" });
  });

  it("draws the tasks asked, with how many times, and says what a question is", async () => {
    network.use(getWorkflowsShowMockHandler(asking));
    renderAt("/workflows/asking");

    await screen.findByRole("complementary");

    const graph = screen.getByTestId("rf__wrapper");

    expect(within(graph).getAllByText("asked")).toHaveLength(3);

    for (const [task, times] of [
      ["advise", 2],
      ["check", 1],
      ["code", 3],
    ] as const) {
      expect(within(graph).getByText(task)).toBeTruthy();
      expect(within(graph).getByText(`×${times}`).title).toBe(
        times === 1 ? `${task} may be asked once in one turn` : `${task} may be asked ${times} times in one turn`,
      );
    }

    expect(within(graph).getByText("A question: goes and comes back, the run stays at its state")).toBeTruthy();
    expect(within(graph).getByText("A way out: taken once, the run moves on")).toBeTruthy();
  });

  it("draws a workflow that asks no task as before: no legend, no count", async () => {
    network.use(getWorkflowsShowMockHandler(reviewed));
    renderAt("/workflows/reviewed");

    await screen.findByRole("complementary");

    const graph = screen.getByTestId("rf__wrapper");

    expect(within(graph).queryByText("asked")).toBeNull();
    expect(within(graph).queryByText(/^×/)).toBeNull();
    expect(within(graph).queryByText(/A question/)).toBeNull();
  });

  it("reads a workflow whose name the URL would cut", async () => {
    network.use(
      http.get("*/api/workflows/:workflow", ({ request }) =>
        new URL(request.url).pathname === "/api/workflows/c%23%3F%25"
          ? HttpResponse.json({ ...reviewed, name: "c#?%" })
          : HttpResponse.json({ title: "Not Found", status: 404 }, { status: 404 }),
      ),
    );

    renderAt(`/workflows/${encodeURIComponent("c#?%")}`);

    expect(await screen.findByText("Codes, then reviews.")).toBeTruthy();
  });

  it("says why flow refuses a workflow", async () => {
    network.use(
      http.get("*/api/workflows/:workflow", () =>
        HttpResponse.json(
          { title: "Unprocessable Entity", status: 422, detail: "workflow.toml:1:1: missing field `first`" },
          { status: 422, headers: { "Content-Type": "application/problem+json" } },
        ),
      ),
    );

    renderAt("/workflows/broken");

    expect((await screen.findByRole("alert")).textContent).toBe(
      "It could not be read: workflow.toml:1:1: missing field `first`",
    );
  });
});
