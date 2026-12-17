import dagre from "@dagrejs/dagre";
import type { WorkflowDetail, WorkflowState, WorkflowTransition } from "#libs/api";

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

/** A workflow, laid out from left to right, as the README draws them. */
export type WorkflowLayout = { states: PlacedState[]; transitions: PlacedTransition[] };

/** The size of a state on the drawing, which its component keeps to. */
export const stateSize = { width: 176, height: 64 };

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

  return { states, transitions };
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
