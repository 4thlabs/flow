import { BaseEdge, EdgeLabelRenderer, type Edge, type EdgeProps } from "@xyflow/react";
import { labelMaxWidth, pathThrough, type PlacedTransition } from "#modules/workflows/helpers/workflow-layout.ts";

/** A way out on the drawing. */
export type TransitionEdge = Edge<PlacedTransition, "transition">;

/**
 * A way out, along the line of the layout, which goes round the states, with its id and its guard at the place the
 * layout kept for them. A guard too long for its label is cut, and given whole on hover.
 */
export function TransitionEdgeView({ data, markerEnd }: EdgeProps<TransitionEdge>) {
  if (data === undefined) {
    return null;
  }

  const { transition, label } = data;

  return (
    <>
      <BaseEdge path={pathThrough(data.points)} {...(markerEnd === undefined ? {} : { markerEnd })} />
      <EdgeLabelRenderer>
        <div
          title={transition.if ?? undefined}
          style={{ transform: `translate(-50%, -50%) translate(${label.x}px, ${label.y}px)`, maxWidth: labelMaxWidth }}
          className="nodrag nopan pointer-events-auto absolute flex flex-col items-center rounded-sm bg-background/90 px-1 text-center"
        >
          <span className="text-xs font-semibold">{transition.id}</span>
          {transition.if == null ? null : (
            <code className="max-w-full truncate font-mono text-[10px] text-muted-foreground">{transition.if}</code>
          )}
        </div>
      </EdgeLabelRenderer>
    </>
  );
}
