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
  /** The state whose ways out the page shows. */
  selected: string;
  /** Called with the state the user clicked, or the one a way out they clicked leaves. */
  onSelect: (state: string) => void;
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
    data: { ...placed, isSelected: placed.state.name === selected },
  }));

  const asked: AskedTaskNode[] = layout.asked.map(placed => ({
    id: taskId(placed.task.name),
    type: "asked",
    position: { x: placed.x, y: placed.y },
    ...askedSize,
    handles: askedHandles,
    data: placed,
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
      onNodeClick={(_event, node) => {
        if (node.type === "state") {
          onSelect(node.data.state.name);
        }
      }}
      onEdgeClick={(_event, edge) => {
        if (edge.type === "transition" && edge.data !== undefined) {
          onSelect(edge.data.from);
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
