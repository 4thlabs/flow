import { describe, expect, it } from "vitest";
import { reviewed } from "#mock/workflows.ts";
import { layoutWorkflow, pathThrough } from "#modules/workflows/helpers/workflow-layout.ts";

describe("layoutWorkflow", () => {
  it("places the states from left to right, from the first one", () => {
    const { states } = layoutWorkflow(reviewed);
    const x = (name: string) => states.find(placed => placed.state.name === name)?.x ?? Number.NaN;

    expect(x("Dev")).toBeLessThan(x("Review"));
    expect(x("Review")).toBeLessThan(x("End"));
    expect(states.filter(placed => placed.isFirst).map(placed => placed.state.name)).toEqual(["Dev"]);
  });

  it("gives each way out its rank among those of its state, and a line from its state to its target", () => {
    const { states, transitions } = layoutWorkflow(reviewed);
    const review = transitions.filter(placed => placed.from === "Review");
    const end = states.find(placed => placed.state.name === "End");

    expect(review.map(placed => [placed.transition.id, placed.rank])).toEqual([
      ["R1", 1],
      ["R2", 2],
    ]);

    expect(transitions).toHaveLength(4);

    const last = review[0]?.points.at(-1);

    expect(last?.x).toBeCloseTo(end?.x ?? Number.NaN, 0);
  });
});

describe("pathThrough", () => {
  it("draws a straight line between two points", () => {
    expect(
      pathThrough([
        { x: 0, y: 0 },
        { x: 10, y: 5 },
      ]),
    ).toBe("M 0 0 L 10 5");
  });

  it("rounds the line at each inner point, through the middle of the next segment", () => {
    expect(
      pathThrough([
        { x: 0, y: 0 },
        { x: 10, y: 0 },
        { x: 10, y: 10 },
      ]),
    ).toBe("M 0 0 Q 10 0 10 5 L 10 10");
  });

  it("draws nothing without a point", () => {
    expect(pathThrough([])).toBe("");
  });
});
