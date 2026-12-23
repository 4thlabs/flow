import {
  Background,
  Controls,
  MarkerType,
  Position,
  ReactFlow,
  type EdgeTypes,
  type NodeHandle,
  type NodeTypes,
} from "@xyflow/react";
import type { WorkflowDetail } from "#libs/api";
import { AskedTaskView, type AskedTaskNode } from "#modules/workflows/components/asked-task.tsx";
import { questionColor, QuestionEdgeView, type QuestionEdge } from "#modules/workflows/components/question-edge.tsx";
import { StateNodeView, type StateNode } from "#modules/workflows/components/state-node.tsx";
import { TransitionEdgeView, type TransitionEdge } from "#modules/workflows/components/transition-edge.tsx";
import { WorkflowLegend } from "#modules/workflows/components/workflow-legend.tsx";
import type { Selection } from "#modules/workflows/helpers/selection.ts";
import { askedSize, layoutWorkflow, stateSize } from "#modules/workflows/helpers/workflow-layout.ts";

const nodeTypes = { state: StateNodeView, asked: AskedTaskView } satisfies NodeTypes;
const edgeTypes = { transition: TransitionEdgeView, question: QuestionEdgeView } satisfies EdgeTypes;

/** The id of the node of a state, apart from that of a task of the same name. */
const stateId = (name: string) => `state:${name}`;

/** The id of the node of a task asked. */
const taskId = (name: string) => `task:${name}`;

/**
 * The handles of a state and of a task asked, where their components put them. Given with the size of each node, they
 * let React Flow draw the lines before it measures the nodes, or where it cannot, as in the tests.
 */
const stateHandles: NodeHandle[] = [
  { type: "target", position: Position.Left, x: 0, y: stateSize.height / 2 },
  { type: "source", position: Position.Right, x: stateSize.width, y: stateSize.height / 2 },
];

const askedHandles: NodeHandle[] = [{ type: "target", position: Position.Top, x: askedSize.width / 2, y: 0 }];

type WorkflowGraphProps = {
  workflow: WorkflowDetail;
  /** What the page shows beside the drawing. */
  selected: Selection;
  /**
   * Called with what the user clicked: a state, or the one a way out leaves; a task asked, or the one a question asks.
   */
  onSelect: (selection: Selection) => void;
};

/**
 * The drawing of a workflow: its states and the ways out of each, the tasks asked and its questions, which the user can
 * move around but not change.
 */
export function WorkflowGraph({ workflow, selected, onSelect }: WorkflowGraphProps) {
  const layout = layoutWorkflow(workflow);

  const states: StateNode[] = layout.states.map(placed => ({
    id: stateId(placed.state.name),
    type: "state",
    position: { x: placed.x, y: placed.y },
    ...stateSize,
    handles: stateHandles,
    data: { ...placed, isSelected: selected.kind === "state" && placed.state.name === selected.name },
  }));

  const asked: AskedTaskNode[] = layout.asked.map(placed => ({
    id: taskId(placed.task.name),
    type: "asked",
    position: { x: placed.x, y: placed.y },
    ...askedSize,
    handles: askedHandles,
    data: { ...placed, isSelected: selected.kind === "task" && placed.task.name === selected.name },
  }));

  const transitions: TransitionEdge[] = layout.transitions.map(placed => ({
    id: `way:${placed.transition.id}`,
    type: "transition",
    source: stateId(placed.from),
    target: stateId(placed.transition.to),
    markerEnd: { type: MarkerType.ArrowClosed },
    data: placed,
  }));

  const arrow = { type: MarkerType.ArrowClosed, color: questionColor };

  const questions: QuestionEdge[] = layout.questions.map(placed => ({
    id: `ask:${placed.from}:${placed.task}`,
    type: "question",
    source: stateId(placed.from),
    target: taskId(placed.task),
    markerStart: arrow,
    markerEnd: arrow,
    data: placed,
  }));

  return (
    <ReactFlow<StateNode | AskedTaskNode, TransitionEdge | QuestionEdge>
      nodes={[...states, ...asked]}
      edges={[...transitions, ...questions]}
      nodeTypes={nodeTypes}
      edgeTypes={edgeTypes}
      nodesDraggable={false}
      nodesConnectable={false}
      elementsSelectable={false}
      onNodeClick={(_event, node) =>
        onSelect(
          node.type === "state"
            ? { kind: "state", name: node.data.state.name }
            : { kind: "task", name: node.data.task.name },
        )
      }
      onEdgeClick={(_event, edge) => {
        if (edge.type === "transition" && edge.data !== undefined) {
          onSelect({ kind: "state", name: edge.data.from });
        }

        if (edge.type === "question" && edge.data !== undefined) {
          onSelect({ kind: "task", name: edge.data.task });
        }
      }}
      fitView
      proOptions={{ hideAttribution: true }}
    >
      <Background />
      <Controls showInteractive={false} />
      {layout.questions.length === 0 ? null : <WorkflowLegend />}
    </ReactFlow>
  );
}
