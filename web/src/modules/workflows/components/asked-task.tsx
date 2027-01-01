import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { cn } from "cn";
import { doneBy } from "#modules/workflows/helpers/done-by.ts";
import { askedSize, type PlacedTask } from "#modules/workflows/helpers/workflow-layout.ts";
import { m } from "#paraglide/messages.js";

/** A task asked on the drawing, with whether it is the one the page shows. */
export type AskedTaskNode = Node<PlacedTask & { isSelected: boolean }, "asked">;

/**
 * A task that a task asks: no state of the run, which stays where it is while it is asked, so it is dashed and muted.
 * Its handle is hidden: a question is drawn along the line of the layout, not from a handle.
 */
export function AskedTaskView({ data }: NodeProps<AskedTaskNode>) {
  const { task, isSelected } = data;

  return (
    <div
      style={askedSize}
      className={cn(
        "flex flex-col justify-center gap-0.5 rounded-xl border-2 border-dashed border-border bg-muted px-3 text-card-foreground",
        isSelected && "ring-2 ring-ring",
      )}
    >
      <Handle type="target" position={Position.Top} className="invisible" />
      <div className="flex items-center gap-2">
        <span className="truncate font-semibold">{task.name}</span>
        <span className="rounded-sm border border-dashed border-graph-question px-1 text-xs text-graph-question">
          {m.workflows_asked_tag()}
        </span>
      </div>
      <span className="truncate text-xs text-muted-foreground">{doneBy(task.agent)}</span>
    </div>
  );
}
