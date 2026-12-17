import { Background, Controls, MarkerType, ReactFlow, type EdgeTypes, type NodeTypes } from "@xyflow/react";
import type { WorkflowDetail } from "#libs/api";
import { StateNodeView, type StateNode } from "#modules/workflows/components/state-node.tsx";
import { TransitionEdgeView, type TransitionEdge } from "#modules/workflows/components/transition-edge.tsx";
import { layoutWorkflow } from "#modules/workflows/helpers/workflow-layout.ts";

const nodeTypes = { state: StateNodeView } satisfies NodeTypes;
const edgeTypes = { transition: TransitionEdgeView } satisfies EdgeTypes;

type WorkflowGraphProps = {
  workflow: WorkflowDetail;
  /** The state whose ways out the page shows. */
  selected: string;
  /** Called with the state the user clicked, or the one a way out they clicked leaves. */
  onSelect: (state: string) => void;
};

/** The drawing of a workflow: its states, and the ways out of each, which the user can move around but not change. */
export function WorkflowGraph({ workflow, selected, onSelect }: WorkflowGraphProps) {
  const layout = layoutWorkflow(workflow);

  const nodes: StateNode[] = layout.states.map(placed => ({
    id: placed.state.name,
    type: "state",
    position: { x: placed.x, y: placed.y },
    data: { ...placed, isSelected: placed.state.name === selected },
  }));

  const edges: TransitionEdge[] = layout.transitions.map(placed => ({
    id: placed.transition.id,
    type: "transition",
    source: placed.from,
    target: placed.transition.to,
    markerEnd: { type: MarkerType.ArrowClosed },
    data: placed,
  }));

  return (
    <ReactFlow
      nodes={nodes}
      edges={edges}
      nodeTypes={nodeTypes}
      edgeTypes={edgeTypes}
      nodesDraggable={false}
      nodesConnectable={false}
      elementsSelectable={false}
      onNodeClick={(_event, node) => onSelect(node.id)}
      onEdgeClick={(_event, edge) => onSelect(edge.source)}
      fitView
      proOptions={{ hideAttribution: true }}
    >
      <Background />
      <Controls showInteractive={false} />
    </ReactFlow>
  );
}
