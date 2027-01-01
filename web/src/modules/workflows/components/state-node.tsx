import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { cn } from "cn";
import { doneBy } from "#modules/workflows/helpers/done-by.ts";
import { stateSize, type PlacedState } from "#modules/workflows/helpers/workflow-layout.ts";
import { m } from "#paraglide/messages.js";

/** A state on the drawing, with whether it is the one the page shows the ways out of. */
export type StateNode = Node<PlacedState & { isSelected: boolean }, "state">;

/**
 * A state: its name, the task a run does there and who does it. The first is marked, and a state that ends the run is
 * round. Its handles are hidden: a way out is drawn along the line of the layout, not from a handle.
 */
export function StateNodeView({ data }: NodeProps<StateNode>) {
  const { state, isFirst, isSelected } = data;

  return (
    <div
      style={stateSize}
      className={cn(
        "flex flex-col justify-center gap-0.5 border-2 bg-card px-3 text-card-foreground shadow-sm",
        state.task == null ? "items-center rounded-full" : "rounded-lg",
        isFirst ? "border-primary" : "border-border",
        isSelected && "ring-2 ring-ring",
      )}
    >
      <Handle type="target" position={Position.Left} className="invisible" />
      <div className="flex items-center gap-2">
        <span className="truncate font-semibold">{state.name}</span>
        {isFirst ? (
          <span className="rounded-sm bg-primary px-1 text-xs text-primary-foreground">
            {m.workflows_state_first()}
          </span>
        ) : null}
      </div>
      {state.task == null ? (
        <span className="text-xs text-muted-foreground">{m.workflows_state_end()}</span>
      ) : (
        <span className="truncate text-xs text-muted-foreground">
          {m.workflows_state_task({ task: state.task })} · {doneBy(state.agent)}
        </span>
      )}
      <Handle type="source" position={Position.Right} className="invisible" />
    </div>
  );
}
