import { describe, expect, it } from "vitest";
import { asking } from "#mock/workflows.ts";
import { layoutBounds, startViewport, startZoom, type Box } from "#modules/workflows/helpers/start-viewport.ts";
import { layoutWorkflow, stateSize } from "#modules/workflows/helpers/workflow-layout.ts";

/** Where a point of the drawing is on the screen, from `viewport`. */
const onScreen = (viewport: { x: number; y: number; zoom: number }, x: number, y: number) => ({
  x: viewport.x + x * viewport.zoom,
  y: viewport.y + y * viewport.zoom,
});

const first: Box = { x: 10, y: 100, ...stateSize };

describe("startViewport", () => {
  it("centres a drawing that fits, at the largest zoom where it does", () => {
    const bounds: Box = { x: 10, y: 20, width: 800, height: 300 };
    const viewport = startViewport(bounds, first, { width: 1048, height: 600 });

    expect(viewport.zoom).toBeCloseTo(1.25);
    expect(onScreen(viewport, 10, 20).x).toBeCloseTo((1048 - 1000) / 2);
    expect(onScreen(viewport, 10, 20).y).toBeCloseTo((600 - 375) / 2);
  });

  it("zooms out to fit, down to the least zoom", () => {
    const bounds: Box = { x: 0, y: 0, width: 1000, height: 300 };
    const viewport = startViewport(bounds, first, { width: 1000, height: 600 });

    expect(viewport.zoom).toBeCloseTo(952 / 1000);
    expect(onScreen(viewport, 0, 0).x).toBeCloseTo(24);
  });

  it("starts a drawing too wide at the least zoom with its first state at the left edge", () => {
    const bounds: Box = { x: 0, y: 0, width: 3000, height: 300 };
    const viewport = startViewport(bounds, first, { width: 1000, height: 600 });

    expect(viewport.zoom).toBe(startZoom.min);
    expect(onScreen(viewport, first.x, first.y).x).toBeCloseTo(24);
    expect(onScreen(viewport, 0, 0).y).toBeCloseTo((600 - 300 * startZoom.min) / 2);
  });

  it("puts the first state of a drawing too tall in the middle of the height", () => {
    const bounds: Box = { x: 0, y: 0, width: 500, height: 3000 };
    const viewport = startViewport(bounds, first, { width: 1000, height: 600 });
    const middle = onScreen(viewport, first.x, first.y + first.height / 2);

    expect(viewport.zoom).toBe(startZoom.min);
    expect(middle.y).toBeCloseTo(300);
    expect(onScreen(viewport, 0, 0).x).toBeCloseTo((1000 - 500 * startZoom.min) / 2);
  });

  // At these sizes, `room / side * side` is a rounding above the room: the drawing fits exactly, and must be centred.
  it("centres a drawing that fits exactly in the height", () => {
    const bounds: Box = { x: 0, y: 0, width: 400, height: 603 };
    const viewport = startViewport(bounds, first, { width: 1000, height: 800 });
    const bottom = onScreen(viewport, 0, bounds.height).y;

    expect(viewport.zoom).toBeCloseTo(752 / 603);
    expect(onScreen(viewport, 0, 0).y).toBeCloseTo(24);
    expect(bottom).toBeCloseTo(776);
  });

  it("centres a drawing that fits exactly in the width", () => {
    const bounds: Box = { x: 0, y: 0, width: 764, height: 300 };
    const viewport = startViewport(bounds, first, { width: 1000, height: 800 });
    const right = onScreen(viewport, bounds.width, 0).x;

    expect(viewport.zoom).toBeCloseTo(952 / 764);
    expect(onScreen(viewport, 0, 0).x).toBeCloseTo(24);
    expect(right).toBeCloseTo(976);
  });
});

describe("layoutBounds", () => {
  it("holds every state and every task asked", () => {
    const layout = layoutWorkflow(asking);
    const bounds = layoutBounds(layout);

    for (const placed of [...layout.states, ...layout.asked]) {
      expect(placed.x).toBeGreaterThanOrEqual(bounds.x);
      expect(placed.y).toBeGreaterThanOrEqual(bounds.y);
    }

    for (const placed of layout.states) {
      expect(placed.x + stateSize.width).toBeLessThanOrEqual(bounds.x + bounds.width);
      expect(placed.y + stateSize.height).toBeLessThanOrEqual(bounds.y + bounds.height);
    }
  });
});
