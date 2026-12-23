import { describe, expect, it } from "vitest";
import { asking, reviewed } from "#mock/workflows.ts";
import { askedSize, layoutWorkflow, pathThrough, stateSize } from "#modules/workflows/helpers/workflow-layout.ts";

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

describe("layoutWorkflow, with the tasks asked", () => {
  it("draws no task asked and no question in a workflow that asks none", () => {
    const { asked, questions } = layoutWorkflow(reviewed);

    expect(asked).toEqual([]);
    expect(questions).toEqual([]);
  });

  it("leaves the states where they are without the questions", () => {
    const silent = { ...asking, tasks: asking.tasks.map(task => ({ ...task, asks: [] })) };

    expect(layoutWorkflow(asking).states).toEqual(layoutWorkflow(silent).states);
    expect(layoutWorkflow(asking).transitions).toEqual(layoutWorkflow(silent).transitions);
  });

  it("puts each task asked below every state and way out, under the states that ask it, and none over another", () => {
    const { states, transitions, asked } = layoutWorkflow(asking);

    const lowest = Math.max(
      ...states.map(placed => placed.y + stateSize.height),
      ...transitions.flatMap(placed => placed.points.map(point => point.y)),
    );

    const lead = states.find(placed => placed.state.name === "Lead");
    const leadCentre = (lead?.x ?? Number.NaN) + stateSize.width / 2;
    const centres = asked.map(placed => placed.x + askedSize.width / 2);

    expect(asked.map(placed => placed.task.name).toSorted()).toEqual(["advise", "check", "code"]);

    for (const placed of asked) {
      expect(placed.y).toBeGreaterThan(lowest);
    }

    for (const [index, placed] of asked.entries()) {
      const next = asked[index + 1];

      if (next !== undefined) {
        expect(next.x).toBeGreaterThanOrEqual(placed.x + askedSize.width);
      }
    }

    // Pushed apart from one place, they stay around it: the first starts there, under the state that asks them all.
    expect(centres[0]).toBeCloseTo(leadCentre, 0);
  });

  it("gives one question per state and task asked, with its times, from the state to the task", () => {
    const { states, asked, questions } = layoutWorkflow(asking);
    const lead = states.find(placed => placed.state.name === "Lead");

    expect(questions.map(placed => [placed.from, placed.task, placed.times])).toEqual([
      ["Lead", "advise", 2],
      ["Lead", "check", 1],
      ["Lead", "code", 3],
    ]);

    for (const question of questions) {
      const target = asked.find(placed => placed.task.name === question.task);
      const start = question.points[0];
      const end = question.points.at(-1);

      expect(start?.y).toBe((lead?.y ?? Number.NaN) + stateSize.height);
      expect(start?.x).toBeGreaterThan(lead?.x ?? Number.NaN);
      expect(start?.x).toBeLessThan((lead?.x ?? Number.NaN) + stateSize.width);
      expect(end?.y).toBe(target?.y);
      expect(end?.x).toBeGreaterThan(target?.x ?? Number.NaN);
      expect(end?.x).toBeLessThan((target?.x ?? Number.NaN) + askedSize.width);
      expect(question.label.y).toBeLessThan(target?.y ?? Number.NaN);
    }

    // Each leaves its state at a place of its own, and runs along a lane of its own.
    expect(new Set(questions.map(placed => placed.points[0]?.x)).size).toBe(3);
    expect(new Set(questions.map(placed => placed.points[2]?.y)).size).toBe(3);
  });

  it("gives a question to each state whose task asks, toward one node per task asked", () => {
    const twice = {
      ...asking,
      states: asking.states.map(state => (state.name === "Check" ? { ...state, task: "lead", agent: "lead" } : state)),
    };

    const { asked, questions } = layoutWorkflow(twice);
    const code = questions.filter(placed => placed.task === "code");

    expect(asked).toHaveLength(3);
    expect(code.map(placed => placed.from)).toEqual(["Check", "Lead"]);
    // They come to it at two places, where their counts are apart.
    expect(code[0]?.label.x).not.toBe(code[1]?.label.x);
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
