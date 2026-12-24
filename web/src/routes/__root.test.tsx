import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { getWorkflowsListMockHandler, getWorkflowsShowMockHandler } from "#libs/api/mock";
import { network } from "#mock/network.ts";
import { renderAt } from "#mock/page.tsx";
import { reviewed } from "#mock/workflows.ts";

/** The entry of the workflows in the menu. */
const workflowsEntry = async () =>
  within(await screen.findByRole("navigation", { name: "Menu" })).getByRole("link", { name: "Workflows" });

/** The sidebar of the frame, on a wide screen, with whether it is expanded or collapsed. */
const sidebar = () => {
  const found = document.querySelector<HTMLElement>('[data-slot="sidebar"]');

  if (found === null) {
    throw new Error("the page has no sidebar");
  }

  return found;
};

describe("the frame", () => {
  afterEach(() => {
    document.cookie = "sidebar_state=; max-age=0; path=/";
  });

  it("heads its sidebar with flow's name, a link to the start", async () => {
    network.use(getWorkflowsListMockHandler([]));
    renderAt("/workflows");

    expect(await screen.findByRole("link", { name: "flow" })).toHaveProperty("href", "http://localhost:3000/");
  });

  it("marks the entry of the workflows on their list", async () => {
    network.use(getWorkflowsListMockHandler([]));
    renderAt("/workflows");

    const entry = await workflowsEntry();

    expect(entry.getAttribute("href")).toBe("/workflows");
    expect(entry.getAttribute("aria-current")).toBe("page");
    expect(entry.hasAttribute("data-active")).toBe(true);
  });

  it("marks it on a page under it too", async () => {
    network.use(getWorkflowsShowMockHandler(reviewed));
    renderAt("/workflows/reviewed");

    const entry = await workflowsEntry();

    expect(entry.getAttribute("aria-current")).toBe("page");
    expect(entry.hasAttribute("data-active")).toBe(true);
  });

  it("folds its sidebar, and stays folded on the next visit", async () => {
    network.use(getWorkflowsListMockHandler([]));

    const first = renderAt("/workflows");

    await workflowsEntry();
    expect(sidebar().getAttribute("data-state")).toBe("expanded");

    fireEvent.click(within(sidebar()).getByRole("button", { name: "Fold or open the menu" }));
    expect(sidebar().getAttribute("data-state")).toBe("collapsed");

    first.unmount();
    renderAt("/workflows");
    await workflowsEntry();

    expect(sidebar().getAttribute("data-state")).toBe("collapsed");
  });
});

describe("the frame on a narrow screen", () => {
  const wide = window.innerWidth;

  afterEach(() => {
    window.innerWidth = wide;
  });

  it("opens the menu over the page, and closes it on the page chosen", async () => {
    window.innerWidth = 500;
    network.use(getWorkflowsListMockHandler([]));
    renderAt("/workflows");

    await screen.findByText("There is no workflow.");
    expect(screen.queryByRole("navigation", { name: "Menu" })).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Fold or open the menu" }));
    fireEvent.click(await workflowsEntry());

    await waitFor(() => expect(screen.queryByRole("navigation", { name: "Menu" })).toBeNull());
  });
});
