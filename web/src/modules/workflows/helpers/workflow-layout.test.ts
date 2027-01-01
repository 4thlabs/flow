import { describe, expect, it } from "vitest";
import type { WorkflowDetail } from "#libs/api";
import { asking, reviewed } from "#mock/workflows.ts";
import {
  askedSize,
  labelSize,
  layoutWorkflow,
  pathThrough,
  stateSize,
  type PlacedQuestion,
  type PlacedState,
  type Point,
  type WorkflowLayout,
} from "#modules/workflows/helpers/workflow-layout.ts";

/** A box of the drawing: `x` and `y` are its top left corner. */
type Box = { x: number; y: number; width: number; height: number };

/** The box of a state. */
function stateBox(placed: PlacedState): Box {
  return { x: placed.x, y: placed.y, ...stateSize };
}

/** The boxes of the labels of the ways out, around the place the layout kept for each. */
function labelBoxes(layout: WorkflowLayout): Box[] {
  return layout.transitions.map(placed => {
    const size = labelSize(placed.transition);

    return { x: placed.label.x - size.width / 2, y: placed.label.y - size.height / 2, ...size };
  });
}

/** The straight pieces of a question, from one of its points to the next. */
function segments(question: PlacedQuestion): [Point, Point][] {
  return question.points.slice(1).map((point, index) => [question.points[index] ?? point, point]);
}

/** Whether a straight piece goes into `box`: along its border is not in it. */
function meets([from, to]: [Point, Point], box: Box): boolean {
  return (
    Math.min(from.x, to.x) < box.x + box.width &&
    Math.max(from.x, to.x) > box.x &&
    Math.min(from.y, to.y) < box.y + box.height &&
    Math.max(from.y, to.y) > box.y
  );
}

/** Whether `point` is on the border of the box of `placed`. */
function isOnBorder(point: Point | undefined, placed: PlacedState | undefined): boolean {
  if (point === undefined || placed === undefined) {
    return false;
  }

  const right = placed.x + stateSize.width;
  const bottom = placed.y + stateSize.height;
  const isWithinX = point.x >= placed.x && point.x <= right;
  const isWithinY = point.y >= placed.y && point.y <= bottom;

  return (
    (isWithinX && (point.y === placed.y || point.y === bottom)) ||
    (isWithinY && (point.x === placed.x || point.x === right))
  );
}

/** The x of each piece of `question` that goes down. */
function downs(question: PlacedQuestion): number[] {
  return segments(question).flatMap(([from, to]) => (from.x === to.x && from.y !== to.y ? [from.x] : []));
}

/**
 * A workflow whose `Start` goes to `Middle`, or past it to `End`, with a guard: the label of that way out is in the
 * column of `Middle`, under it. Its task `task` asks `advise`.
 */
function skipping(task: string | undefined): WorkflowDetail {
  const named = (name: string) => ({
    name,
    agent: "one",
    asks: name === task ? [{ task: "advise", times: 1 }] : [],
  });

  return {
    name: "skipping",
    description: "A way out past a state.",
    first: "Start",
    states: [
      { name: "End", next: [] },
      { name: "Middle", task: "middle", agent: "one", next: [{ id: "M1", to: "End" }] },
      {
        name: "Start",
        task: "start",
        agent: "one",
        next: [
          { id: "S1", if: "a long guard here", to: "End" },
          { id: "S2", to: "Middle" },
        ],
      },
    ],
    tasks: [{ ...named("advise"), agent: "sage" }, named("middle"), named("start")],
    agents: [],
    lets: [],
    points: [],
  };
}

/** A workflow whose `Up` and `Down` are in one column, after `Start`, and whose task `task` asks `advise`. */
function column(task: string | undefined): WorkflowDetail {
  const named = (name: string) => ({
    name,
    agent: "one",
    asks: name === task ? [{ task: "advise", times: 1 }] : [],
  });

  return {
    name: "column",
    description: "Two states in one column.",
    first: "Start",
    states: [
      { name: "Down", task: "down", agent: "one", next: [{ id: "D1", to: "End" }] },
      { name: "End", next: [] },
      {
        name: "Start",
        task: "start",
        agent: "one",
        next: [
          { id: "S1", if: "true", to: "Up" },
          { id: "S2", to: "Down" },
        ],
      },
      { name: "Up", task: "up", agent: "one", next: [{ id: "U1", to: "End" }] },
    ],
    tasks: [{ ...named("advise"), agent: "sage" }, named("down"), named("start"), named("up")],
    agents: [],
    lets: [],
    points: [],
  };
}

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
      const end = question.points.at(-1);

      expect(isOnBorder(question.points[0], lead)).toBe(true);
      expect(end?.y).toBe(target?.y);
      expect(end?.x).toBeGreaterThan(target?.x ?? Number.NaN);
      expect(end?.x).toBeLessThan((target?.x ?? Number.NaN) + askedSize.width);
      expect(question.label.y).toBeLessThan(target?.y ?? Number.NaN);
    }

    // Each leaves its state at a place of its own, and runs along a lane of its own, just before its last turn.
    expect(new Set(questions.map(placed => `${placed.points[0]?.x} ${placed.points[0]?.y}`)).size).toBe(3);
    expect(new Set(questions.map(placed => placed.points.at(-3)?.y)).size).toBe(3);
  });

  it("goes round a state below the one that asks, by its side", () => {
    const { states } = layoutWorkflow(column(undefined));

    const [upper, lower] = states
      .filter(placed => placed.state.name === "Up" || placed.state.name === "Down")
      .toSorted((one, other) => one.y - other.y);

    // The two states are in one column: a line straight down from the upper one would go through the lower one.
    expect(lower).toBeDefined();
    expect(upper?.x).toBe(lower?.x);

    const { questions } = layoutWorkflow(column(upper?.state.task ?? undefined));

    expect(questions.map(question => question.from)).toEqual([upper?.state.name]);

    for (const question of questions) {
      expect(isOnBorder(question.points[0], upper)).toBe(true);
      expect(segments(question).filter(piece => lower !== undefined && meets(piece, stateBox(lower)))).toEqual([]);
    }
  });

  it("crosses no state but its own, and passes under no label of a way out", () => {
    const workflows = [asking, column("up"), column("down"), column("start"), skipping("middle"), skipping("start")];

    for (const workflow of workflows) {
      const layout = layoutWorkflow(workflow);

      for (const question of layout.questions) {
        const others = layout.states.filter(placed => placed.state.name !== question.from).map(stateBox);
        const boxes = [...others, ...labelBoxes(layout)];

        expect(boxes.filter(box => segments(question).some(piece => meets(piece, box)))).toEqual([]);
      }
    }
  });

  it("goes round the label of a way out below the state that asks, by its side", () => {
    const layout = layoutWorkflow(skipping(undefined));
    const middle = layout.states.find(placed => placed.state.name === "Middle");
    const skip = labelBoxes(layout)[layout.transitions.findIndex(placed => placed.transition.id === "S1")];

    // The label of the way out from Start to End is under Middle: a line straight down from Middle would pass under it.
    expect(middle).toBeDefined();
    expect(skip).toBeDefined();
    expect(skip?.y).toBeGreaterThan((middle?.y ?? Number.NaN) + stateSize.height);
    expect(skip?.x).toBeLessThan((middle?.x ?? Number.NaN) + stateSize.width / 2);
    expect((skip?.x ?? Number.NaN) + (skip?.width ?? Number.NaN)).toBeGreaterThan(
      (middle?.x ?? Number.NaN) + stateSize.width / 2,
    );

    const { questions } = layoutWorkflow(skipping("middle"));

    expect(questions.map(question => question.from)).toEqual(["Middle"]);

    for (const question of questions) {
      expect(isOnBorder(question.points[0], middle)).toBe(true);
      expect(segments(question).filter(piece => skip !== undefined && meets(piece, skip))).toEqual([]);
    }
  });

  it("comes to its task off the lines of the others that go down", () => {
    const { questions } = layoutWorkflow(asking);

    for (const question of questions) {
      const end = question.points.at(-1)?.x ?? Number.NaN;

      const near = questions
        .filter(other => other !== question)
        .flatMap(downs)
        .filter(x => Math.abs(x - end) < 16);

      expect(near).toEqual([]);
    }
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
