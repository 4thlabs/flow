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

  it("says that flow does a task with no agent", async () => {
    const published = {
      ...reviewed,
      states: reviewed.states.map(state => (state.name === "Fix" ? { ...state, agent: null } : state)),
      tasks: reviewed.tasks.map(task => (task.name === "fix" ? { ...task, agent: null } : task)),
    };

    network.use(getWorkflowsShowMockHandler(published));
    renderAt("/workflows/reviewed?state=Fix");

    const panel = await screen.findByRole("complementary");

    expect(within(panel).getByText("does fix · by flow itself")).toBeTruthy();
    expect(within(panel).queryByText("A run ends here.")).toBeNull();
    expect(within(screen.getByTestId("rf__wrapper")).getByText("does fix · by flow itself")).toBeTruthy();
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

    const legend = screen.getByRole("note");

    expect(within(legend).getByText("A question: goes and comes back, the run stays at its state")).toBeTruthy();
    expect(within(legend).getByText("A way out: taken once, the run moves on")).toBeTruthy();
  });

  it("puts the legend under the drawing, out of it, so that it covers none of it", async () => {
    network.use(getWorkflowsShowMockHandler(asking));
    renderAt("/workflows/asking");

    await screen.findByRole("complementary");

    const legend = screen.getByRole("note");

    expect(legend.closest(".react-flow")).toBeNull();
    expect(within(screen.getByTestId("rf__wrapper")).queryByText(/A question/)).toBeNull();
  });

  it("draws a workflow that asks no task as before: no legend, no count", async () => {
    network.use(getWorkflowsShowMockHandler(reviewed));
    renderAt("/workflows/reviewed");

    await screen.findByRole("complementary");

    const graph = screen.getByTestId("rf__wrapper");

    expect(within(graph).queryByText("asked")).toBeNull();
    expect(within(graph).queryByText(/^×/)).toBeNull();
    expect(screen.queryByText(/A question/)).toBeNull();
  });

  it("gives a task asked: what it is for, its agent, and who asks it how many times", async () => {
    network.use(getWorkflowsShowMockHandler(asking));
    renderAt("/workflows/asking?task=advise");

    const panel = await screen.findByRole("complementary");

    expect(within(panel).getByText("advise")).toBeTruthy();
    expect(within(panel).getByText("A choice of design.")).toBeTruthy();
    expect(within(panel).getByText("by sage")).toBeTruthy();
    expect(within(panel).getByText("claude · opus · high")).toBeTruthy();
    expect(within(panel).getByText("A new conversation for each task")).toBeTruthy();

    const askers = within(panel).getByRole("list", { name: "Asked by" });

    expect(askers.textContent).toBe("Lead does lead ×2");
    expect(within(askers).getByText("×2").title).toBe("advise may be asked 2 times in one turn");
    expect(within(panel).queryByText(/Also the task/)).toBeNull();
  });

  it("says that a task asked is the task of a state too", async () => {
    network.use(getWorkflowsShowMockHandler(asking));

    const { router } = renderAt("/workflows/asking?task=check");
    const panel = await screen.findByRole("complementary");
    const states = within(panel).getByRole("list", { name: "Also the task of the state" });

    expect(states.textContent).toBe("Check");

    fireEvent.click(within(states).getByRole("button", { name: "Check" }));

    expect(router.state.location.search).toEqual({ state: "Check" });
    expect(await within(panel).findByText("C1")).toBeTruthy();
  });

  it("selects a task asked that the user clicks, or the one a question asks", async () => {
    network.use(getWorkflowsShowMockHandler(asking));

    const { router } = renderAt("/workflows/asking");
    const panel = await screen.findByRole("complementary");
    const graph = screen.getByTestId("rf__wrapper");

    fireEvent.click(within(graph).getByText("code"));

    expect(router.state.location.search).toEqual({ task: "code" });
    expect(await within(panel).findByText("A part of the work, to code.")).toBeTruthy();

    fireEvent.click(within(graph).getByTestId("rf__edge-ask:Lead:advise"));

    expect(router.state.location.search).toEqual({ task: "advise" });
    expect(await within(panel).findByText("A choice of design.")).toBeTruthy();
  });

  it("lists what the task of a state asks, and selects a task the user clicks there", async () => {
    network.use(getWorkflowsShowMockHandler(asking));

    const { router } = renderAt("/workflows/asking?state=Lead");
    const panel = await screen.findByRole("complementary");
    const asks = within(panel).getByRole("list", { name: "Asks, in one of its turns" });

    expect(
      within(asks)
        .getAllByRole("listitem")
        .map(ask => ask.textContent),
    ).toEqual(["advise ×2A choice of design.", "check ×1", "code ×3A part of the work, to code."]);

    expect(within(panel).getByText("claude · opus · max")).toBeTruthy();
    expect(within(panel).getByText("One conversation for all its tasks of the run")).toBeTruthy();

    fireEvent.click(within(asks).getByRole("button", { name: "code" }));

    expect(router.state.location.search).toEqual({ task: "code" });
  });

  it("gives the agent of a state that asks nothing, and no section of asks", async () => {
    network.use(getWorkflowsShowMockHandler(reviewed));
    renderAt("/workflows/reviewed?state=Review");

    const panel = await screen.findByRole("complementary");

    expect(within(panel).getByText("claude · sonnet · medium")).toBeTruthy();
    expect(within(panel).getByText("A new conversation for each task")).toBeTruthy();
    expect(within(panel).queryByText("Asks, in one of its turns")).toBeNull();
  });

  it("shows only the names for a task or a state that the workflow does not ask or have", async () => {
    network.use(getWorkflowsShowMockHandler(asking));

    for (const path of ["/workflows/asking?task=lead", "/workflows/asking?task=none", "/workflows/asking?state=None"]) {
      const view = renderAt(path);
      const panel = await screen.findByRole("complementary");

      expect(within(panel).getByText("Names")).toBeTruthy();
      expect(within(panel).queryByText("by lead")).toBeNull();
      expect(within(panel).queryByText("Ways out, in the order they are tried")).toBeNull();

      view.unmount();
    }
  });

  it("keeps the task when the URL gives a task and a state", async () => {
    network.use(getWorkflowsShowMockHandler(asking));

    renderAt("/workflows/asking?state=Lead&task=code");

    const panel = await screen.findByRole("complementary");

    expect(within(panel).getByText("A part of the work, to code.")).toBeTruthy();
    expect(within(panel).queryByText("L1")).toBeNull();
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

  it("keeps the height of the screen for the drawing only, so that a long refusal is read whole", async () => {
    const problems = Array.from({ length: 80 }, (_, line) => `workflow.toml:${line + 1}:1: unknown field`).join("\n");

    /** Whether `element`, or an element around it, cuts what goes past the height of the screen. */
    const clipped = (element: HTMLElement | null): boolean =>
      element !== null &&
      (/(^|\s)lg:(h-svh|overflow-hidden)(\s|$)/.test(element.className) || clipped(element.parentElement));

    network.use(
      http.get("*/api/workflows/:workflow", ({ params }) =>
        params.workflow === "reviewed"
          ? HttpResponse.json(reviewed)
          : HttpResponse.json(
              { title: "Unprocessable Entity", status: 422, detail: problems },
              { status: 422, headers: { "Content-Type": "application/problem+json" } },
            ),
      ),
    );

    const refused = renderAt("/workflows/broken");

    expect(clipped(await screen.findByRole("alert"))).toBe(false);

    refused.unmount();
    renderAt("/workflows/reviewed");

    expect(clipped(await screen.findByTestId("rf__wrapper"))).toBe(true);
  });
});
