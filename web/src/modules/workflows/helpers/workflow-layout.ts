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

/** The widest label of a way out, which its component keeps to. */
export const labelMaxWidth = 140;

/** The size of a label: its id, and its guard on a second line. A rough measure, which only spaces the drawing. */
function labelSize(transition: WorkflowTransition): { width: number; height: number } {
  const characters = Math.max(transition.id.length, transition.if?.length ?? 0);

  return { width: Math.min(labelMaxWidth, 16 + characters * 6), height: transition.if == null ? 20 : 36 };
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

/**
 * The line of a question: down from `start` to its lane at `lane`, along it, then down to `end`, with round corners,
 * so that it leaves its state and comes to its task straight.
 */
function questionPoints(start: Point, lane: number, end: Point): Point[] {
  const distance = Math.abs(end.x - start.x);

  if (distance < 1) {
    return [start, end];
  }

  const side = Math.sign(end.x - start.x);
  const radius = Math.min(cornerRadius, distance / 2);

  return [
    start,
    { x: start.x, y: lane - radius },
    { x: start.x, y: lane },
    { x: start.x + side * radius, y: lane },
    { x: end.x - side * radius, y: lane },
    { x: end.x, y: lane },
    { x: end.x, y: lane + radius },
    end,
  ];
}

/**
 * Where each task asked and each question of `workflow` is drawn, once its states and its ways out are placed: they
 * stay where they are, and each task asked goes in a band below them, under the states that ask it, with none over
 * another. Each question has its lane between them, the longest the highest, so that the lines from one state do not
 * cross; it leaves its state, and comes to its task, at a place of its own, and its count is just above its task.
 */
function layoutQuestions(
  workflow: WorkflowDetail,
  states: readonly PlacedState[],
  transitions: readonly PlacedTransition[],
): Pick<WorkflowLayout, "asked" | "questions"> {
  const tasks = new Map(workflow.tasks.map(task => [task.name, task]));
  const asksOf = (placed: PlacedState) => tasks.get(placed.state.task ?? "")?.asks ?? [];
  const centre = (placed: PlacedState) => placed.x + stateSize.width / 2;

  const bottom = Math.max(
    0,
    ...states.map(placed => placed.y + stateSize.height),
    ...transitions.flatMap(placed => [
      ...placed.points.map(point => point.y),
      placed.label.y + labelSize(placed.transition).height / 2,
    ]),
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

  // Each line leaves its state in the order of where it goes, and comes to its task in the order of where it is from.
  const starts = new Map(
    states.flatMap(placed => {
      const leaving = lines
        .filter(line => line.placed === placed)
        .toSorted((one, other) => one.target.x - other.target.x);

      const places = spread(placed.x, stateSize.width, leaving.length);

      return leaving.map((line, index) => [line, places[index] ?? centre(placed)] as const);
    }),
  );

  const ends = new Map(
    asked.flatMap(target => {
      const coming = lines
        .filter(line => line.target === target)
        .toSorted((one, other) => (starts.get(one) ?? 0) - (starts.get(other) ?? 0));

      const places = spread(target.x, askedSize.width, coming.length);

      return coming.map((line, index) => [line, places[index] ?? target.x + askedSize.width / 2] as const);
    }),
  );

  const span = (line: (typeof lines)[number]) => Math.abs((ends.get(line) ?? 0) - (starts.get(line) ?? 0));
  const lanes = lines.toSorted((one, other) => span(other) - span(one));

  const questions = lines.map(line => {
    const { placed, ask, target } = line;
    const start = { x: starts.get(line) ?? centre(placed), y: placed.y + stateSize.height };
    const end = { x: ends.get(line) ?? target.x + askedSize.width / 2, y: target.y };
    const lane = bottom + laneGap + lanes.indexOf(line) * laneSpacing;

    return {
      from: placed.state.name,
      task: ask.task,
      times: ask.times,
      points: questionPoints(start, lane, end),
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
