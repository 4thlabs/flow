import dagre from "@dagrejs/dagre";
import type { WorkflowDetail, WorkflowState, WorkflowTask, WorkflowTransition } from "#libs/api";

/** A point of the drawing, in pixels. */
export type Point = { x: number; y: number };

/** A state, where the drawing puts it: `x` and `y` are its top left corner. */
export type PlacedState = {
  state: WorkflowState;
  /** Whether a run starts there. */
  isFirst: boolean;
  x: number;
  y: number;
};

/** A way out of a state, with the line it is drawn along, and where its label goes. */
export type PlacedTransition = {
  transition: WorkflowTransition;
  /** The state it leaves. */
  from: string;
  /** Its place among the ways out of its state, from 1: the order they are tried in. */
  rank: number;
  points: Point[];
  label: Point;
};

/** A task that a task asks, where the drawing puts it: `x` and `y` are its top left corner. */
export type PlacedTask = {
  task: WorkflowTask;
  x: number;
  y: number;
};

/** A question: a task that the task of a state may ask, with the line it is drawn along, and where its label goes. */
export type PlacedQuestion = {
  /** The state whose task asks. */
  from: string;
  /** The task asked. */
  task: string;
  /** The most times it may be asked in one turn. */
  times: number;
  points: Point[];
  label: Point;
};

/**
 * A workflow, laid out from left to right, as the README draws them, with the tasks asked in a band below its states:
 * a question goes and comes back, and the run stays at its state.
 */
export type WorkflowLayout = {
  states: PlacedState[];
  transitions: PlacedTransition[];
  asked: PlacedTask[];
  questions: PlacedQuestion[];
};

/** The size of a state on the drawing, which its component keeps to. */
export const stateSize = { width: 176, height: 64 };

/** The size of a task asked on the drawing, which its component keeps to: a bit smaller than a state, as no run goes there. */
export const askedSize = { width: 160, height: 52 };

/** The space between the lowest state or way out and the first lane of the questions. */
const laneGap = 24;

/** The space between two lanes of questions, so that no question runs along another. */
const laneSpacing = 10;

/** The space between the last lane and the tasks asked, where the counts go. */
const askedGap = 40;

/** The least space between two tasks asked, side by side. */
const askedSpacing = 24;

/** How round a question turns. */
const cornerRadius = 10;

/** The widest label of a way out, which its component keeps to: a guard such as `report.outcome == 'x'` holds in it. */
export const labelMaxWidth = 180;

/**
 * The width of a character of a guard: its font, JetBrains Mono, gives each one 0.6 of its size, which is `text-xs`,
 * 12 px, as the other labels of the drawing.
 */
const characterWidth = 7.2;

/** The height of a line of a label, `text-xs`. */
const lineHeight = 16;

/** The size of a label: its id, and its guard on a second line. A rough measure, which only spaces the drawing. */
export function labelSize(transition: WorkflowTransition): { width: number; height: number } {
  const characters = Math.max(transition.id.length, transition.if?.length ?? 0);
  const lines = transition.if == null ? 1 : 2;

  return { width: Math.min(labelMaxWidth, 16 + characters * characterWidth), height: 4 + lines * lineHeight };
}

/** Where each state and each way out of `workflow` is drawn: the ranks of dagre, as mermaid draws a flowchart. */
export function layoutWorkflow(workflow: WorkflowDetail): WorkflowLayout {
  const graph = new dagre.graphlib.Graph({ multigraph: true });

  graph.setGraph({ rankdir: "LR", nodesep: 30, ranksep: 60, edgesep: 16, marginx: 16, marginy: 16 });

  for (const state of workflow.states) {
    graph.setNode(state.name, { ...stateSize });
  }

  for (const state of workflow.states) {
    for (const transition of state.next) {
      graph.setEdge(state.name, transition.to, { ...labelSize(transition), labelpos: "c" }, transition.id);
    }
  }

  dagre.layout(graph);

  const states = workflow.states.map(state => {
    const { x = 0, y = 0 } = graph.node(state.name);

    return {
      state,
      isFirst: state.name === workflow.first,
      x: x - stateSize.width / 2,
      y: y - stateSize.height / 2,
    };
  });

  const transitions = workflow.states.flatMap(state =>
    state.next.map((transition, index) => {
      const edge = graph.edge(state.name, transition.to, transition.id);

      return {
        transition,
        from: state.name,
        rank: index + 1,
        points: edge.points ?? [],
        label: { x: edge.x ?? 0, y: edge.y ?? 0 },
      };
    }),
  );

  const { asked, questions } = layoutQuestions(workflow, states, transitions);

  return { states, transitions, asked, questions };
}

/** `count` places along a side `length` long, from `start`, spread evenly, none at its ends. */
function spread(start: number, length: number, count: number): number[] {
  return Array.from({ length: count }, (_, index) => start + (length * (index + 1)) / (count + 1));
}

/** A box of the drawing, which a question goes round: `x` and `y` are its top left corner. */
type Box = { x: number; y: number; width: number; height: number };

/**
 * The points of a line that turns at `corners`, square, with a point on each side of each turn, so that `pathThrough`
 * rounds it there only: the line stays straight between its turns.
 */
function roundCorners(corners: readonly Point[]): Point[] {
  const distinct = corners.filter((point, index) => {
    const previous = corners[index - 1];

    return previous === undefined || previous.x !== point.x || previous.y !== point.y;
  });

  const [first, ...rest] = distinct;
  const last = rest.at(-1);

  if (first === undefined || last === undefined) {
    return distinct;
  }

  const turns = rest.slice(0, -1).flatMap((corner, index) => {
    const before = distinct[index] ?? first;
    const after = distinct[index + 2] ?? last;
    const into = { x: Math.sign(corner.x - before.x), y: Math.sign(corner.y - before.y) };
    const out = { x: Math.sign(after.x - corner.x), y: Math.sign(after.y - corner.y) };

    if (into.x === out.x && into.y === out.y) {
      return [];
    }

    const radius = Math.min(
      cornerRadius,
      (Math.abs(corner.x - before.x) + Math.abs(corner.y - before.y)) / 2,
      (Math.abs(after.x - corner.x) + Math.abs(after.y - corner.y)) / 2,
    );

    return [
      { x: corner.x - into.x * radius, y: corner.y - into.y * radius },
      corner,
      { x: corner.x + out.x * radius, y: corner.y + out.y * radius },
    ];
  });

  return [first, ...turns, last];
}

/** The least space between the end of a question and a line of another that goes down beside it. */
const endSpacing = 16;

/** The space beside a state on the side of the drawing, where no other column is. */
const sideMargin = 16;

/**
 * Where each task asked and each question of `workflow` is drawn, once its states and its ways out are placed: they
 * stay where they are, and each task asked goes in a band below them, under the states that ask it, with none over
 * another. Each question has its lane between them, the longest the highest, so that the lines from one state do not
 * cross, and its count is just above its task.
 *
 * A question leaves its state at a place of its own: by the bottom, or, when a state is below its own, by the side
 * nearer its task, down the space between two columns, so that it crosses no other state. It comes to its task at a
 * place of its own too, apart from the lines that go down beside it, so that two lines never read as one.
 */
function layoutQuestions(
  workflow: WorkflowDetail,
  states: readonly PlacedState[],
  transitions: readonly PlacedTransition[],
): Pick<WorkflowLayout, "asked" | "questions"> {
  const tasks = new Map(workflow.tasks.map(task => [task.name, task]));
  const asksOf = (placed: PlacedState) => tasks.get(placed.state.task ?? "")?.asks ?? [];
  const centre = (placed: PlacedState) => placed.x + stateSize.width / 2;
  const stateBox = (placed: PlacedState): Box => ({ x: placed.x, y: placed.y, ...stateSize });

  const labelBoxes = transitions.map(placed => {
    const size = labelSize(placed.transition);

    return { x: placed.label.x - size.width / 2, y: placed.label.y - size.height / 2, ...size };
  });

  const bottom = Math.max(
    0,
    ...states.map(placed => placed.y + stateSize.height),
    ...transitions.map(placed => Math.max(...placed.points.map(point => point.y))),
    ...labelBoxes.map(box => box.y + box.height),
  );

  const left = Math.min(...states.map(placed => placed.x));
  const askedNames = new Set(workflow.tasks.flatMap(task => task.asks.map(ask => ask.task)));

  const wanted = [...askedNames].flatMap(name => {
    const task = tasks.get(name);

    if (task === undefined) {
      return [];
    }

    const centres = states.filter(placed => asksOf(placed).some(ask => ask.task === name)).map(centre);

    const x =
      centres.length === 0 ? left : centres.reduce((sum, x) => sum + x, 0) / centres.length - askedSize.width / 2;

    return [{ task, x }];
  });

  wanted.sort((one, other) => one.x - other.x || one.task.name.localeCompare(other.task.name));

  const asks = states.flatMap(placed => asksOf(placed).map(ask => ({ placed, ask })));
  const top = bottom + laneGap + Math.max(0, asks.length - 1) * laneSpacing + askedGap;
  const asked: PlacedTask[] = [];

  for (const { task, x } of wanted) {
    const previous = asked.at(-1);
    const least = previous === undefined ? x : previous.x + askedSize.width + askedSpacing;

    asked.push({ task, x: Math.max(x, least), y: top });
  }

  const askedAt = new Map(asked.map(placed => [placed.task.name, placed]));

  const lines = asks.flatMap(({ placed, ask }) => {
    const target = askedAt.get(ask.task);

    return target === undefined ? [] : [{ placed, ask, target }];
  });

  type Line = (typeof lines)[number];

  const targetCentre = (line: Line) => line.target.x + askedSize.width / 2;

  // A state with another state, or the label of a way out, below it: a line from its bottom would go through that one,
  // or under that label, which hides it.
  const isAbove = (placed: PlacedState) =>
    [...states.filter(other => other !== placed).map(stateBox), ...labelBoxes].some(
      box =>
        box.y + box.height > placed.y + stateSize.height &&
        box.x < placed.x + stateSize.width &&
        box.x + box.width > placed.x,
    );

  const side = (line: Line) =>
    isAbove(line.placed) ? (targetCentre(line) < centre(line.placed) ? "left" : "right") : "bottom";

  // Where each line leaves its state, and the x of the line that goes down from there to its lane.
  const starts = new Map<Line, Point>();
  const downs = new Map<Line, number>();

  for (const placed of states) {
    const leaving = lines
      .filter(line => line.placed === placed && side(line) === "bottom")
      .toSorted((one, other) => one.target.x - other.target.x);

    const places = spread(placed.x, stateSize.width, leaving.length);

    for (const [index, line] of leaving.entries()) {
      const x = places[index] ?? centre(placed);

      starts.set(line, { x, y: placed.y + stateSize.height });
      downs.set(line, x);
    }
  }

  // The lines by a side go down the space beside it, up to the nearest box of the next column, each at an x of its
  // own: the one that leaves the highest the farthest, so that none crosses another as it leaves.
  for (const way of ["left", "right"] as const) {
    const edgeOf = (placed: PlacedState) => (way === "right" ? placed.x + stateSize.width : placed.x);
    const leaving = lines.filter(line => side(line) === way);

    for (const edge of new Set(leaving.map(line => edgeOf(line.placed)))) {
      const group = leaving.filter(line => edgeOf(line.placed) === edge);

      const reach = (line: Line) => {
        const near = [...states.map(stateBox), ...labelBoxes]
          .filter(box => box.y < bottom && box.y + box.height > line.placed.y)
          .flatMap(box => {
            if (way === "right") {
              return box.x >= edge ? [box.x] : [];
            }

            return box.x + box.width <= edge ? [box.x + box.width] : [];
          });

        return way === "right" ? Math.min(edge + 2 * sideMargin, ...near) : Math.max(edge - 2 * sideMargin, ...near);
      };

      const far = way === "right" ? Math.min(...group.map(reach)) : Math.max(...group.map(reach));

      const sorted = group.toSorted(
        (one, other) =>
          one.placed.y - other.placed.y ||
          (way === "right" ? targetCentre(other) - targetCentre(one) : targetCentre(one) - targetCentre(other)),
      );

      const places = spread(Math.min(edge, far), Math.abs(far - edge), sorted.length);
      const farthestFirst = way === "right" ? places.toReversed() : places;

      for (const [index, line] of sorted.entries()) {
        downs.set(line, farthestFirst[index] ?? edge);
      }

      for (const placed of new Set(sorted.map(line => line.placed))) {
        const own = sorted.filter(line => line.placed === placed);
        const heights = spread(placed.y + stateSize.height / 2, stateSize.height / 2, own.length);

        for (const [index, line] of own.entries()) {
          starts.set(line, { x: edge, y: heights[index] ?? placed.y + stateSize.height / 2 });
        }
      }
    }
  }

  // Each line comes to its task in the order of where it goes down from, then off the lines that go down near it.
  const ends = new Map<Line, number>();

  for (const target of asked) {
    const coming = lines
      .filter(line => line.target === target)
      .toSorted((one, other) => (downs.get(one) ?? 0) - (downs.get(other) ?? 0));

    const places = spread(target.x, askedSize.width, coming.length);

    for (const [index, line] of coming.entries()) {
      const wished = places[index] ?? targetCentre(line);

      const others = [
        ...lines.filter(other => other !== line).flatMap(other => downs.get(other) ?? []),
        ...ends.values(),
      ];

      const candidates = Array.from({ length: askedSize.width / 4 + 1 }, (_, step) => target.x + step * 4).filter(
        x => x >= target.x + endSpacing && x <= target.x + askedSize.width - endSpacing,
      );

      const clear = candidates.filter(x => others.every(other => Math.abs(other - x) >= endSpacing));
      const nearest = clear.toSorted((one, other) => Math.abs(one - wished) - Math.abs(other - wished))[0];

      ends.set(line, nearest ?? wished);
    }
  }

  const span = (line: Line) => Math.abs((ends.get(line) ?? 0) - (downs.get(line) ?? 0));
  const lanes = lines.toSorted((one, other) => span(other) - span(one));

  const questions = lines.map(line => {
    const { placed, ask, target } = line;
    const start = starts.get(line) ?? { x: centre(placed), y: placed.y + stateSize.height };
    const down = downs.get(line) ?? start.x;
    const end = { x: ends.get(line) ?? targetCentre(line), y: target.y };
    const lane = bottom + laneGap + lanes.indexOf(line) * laneSpacing;

    return {
      from: placed.state.name,
      task: ask.task,
      times: ask.times,
      points: roundCorners([start, { x: down, y: start.y }, { x: down, y: lane }, { x: end.x, y: lane }, end]),
      label: { x: end.x, y: end.y - askedGap / 2 + laneSpacing / 2 },
    };
  });

  return { asked, questions };
}

/** The SVG path of a line through `points`, rounded at each inner point, as a curve that passes by their middles. */
export function pathThrough(points: readonly Point[]): string {
  const [start, ...rest] = points;

  if (start === undefined) {
    return "";
  }

  const end = rest.at(-1) ?? start;
  const inner = rest.slice(0, -1);

  const curves = inner.map((point, index) => {
    const next = rest[index + 1] ?? end;

    return `Q ${point.x} ${point.y} ${(point.x + next.x) / 2} ${(point.y + next.y) / 2}`;
  });

  return [`M ${start.x} ${start.y}`, ...curves, `L ${end.x} ${end.y}`].join(" ");
}
