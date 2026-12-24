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
import { useRef } from "react";
import type { WorkflowDetail } from "#libs/api";
import { AskedTaskView, type AskedTaskNode } from "#modules/workflows/components/asked-task.tsx";
import { questionColor, QuestionEdgeView, type QuestionEdge } from "#modules/workflows/components/question-edge.tsx";
import { StateNodeView, type StateNode } from "#modules/workflows/components/state-node.tsx";
import { TransitionEdgeView, type TransitionEdge } from "#modules/workflows/components/transition-edge.tsx";
import { WorkflowLegend } from "#modules/workflows/components/workflow-legend.tsx";
import type { Selection } from "#modules/workflows/helpers/selection.ts";
import { layoutBounds, startViewport } from "#modules/workflows/helpers/start-viewport.ts";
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
 * move around but not change, and under it the legend of its lines, which covers none of it.
 */
export function WorkflowGraph({ workflow, selected, onSelect }: WorkflowGraphProps) {
  const pane = useRef<HTMLDivElement>(null);
  const layout = layoutWorkflow(workflow);
  const firstState = layout.states.find(placed => placed.isFirst) ?? layout.states[0];
  const first = { x: firstState?.x ?? 0, y: firstState?.y ?? 0, ...stateSize };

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
    <div className="flex h-full flex-col">
      <div ref={pane} className="min-h-0 flex-1">
        <ReactFlow<StateNode | AskedTaskNode, TransitionEdge | QuestionEdge>
          // Another workflow starts from its own viewport.
          key={workflow.name}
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
          // Sized by the layout, not measured: the nodes are where it puts them as soon as the drawing starts.
          onInit={instance =>
            void instance.setViewport(
              startViewport(layoutBounds(layout), first, {
                width: pane.current?.clientWidth ?? 0,
                height: pane.current?.clientHeight ?? 0,
              }),
            )
          }
          minZoom={0.2}
          proOptions={{ hideAttribution: true }}
        >
          <Background />
          <Controls showInteractive={false} />
        </ReactFlow>
      </div>
      {layout.questions.length === 0 ? null : <WorkflowLegend />}
    </div>
  );
}
