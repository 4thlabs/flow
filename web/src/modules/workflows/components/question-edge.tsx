import { BaseEdge, EdgeLabelRenderer, type Edge, type EdgeProps } from "@xyflow/react";
import { pathThrough, type PlacedQuestion } from "#modules/workflows/helpers/workflow-layout.ts";
import { m } from "#paraglide/messages.js";

/** A question on the drawing. */
export type QuestionEdge = Edge<PlacedQuestion, "question">;

/** The colour of a question, apart from the ways out: the theme's `--graph-question`. */
export const questionColor = "var(--graph-question)";

/**
 * A question, along the line of the layout: dashed, with an arrow at each end, as it goes and comes back while the run
 * stays at its state, and the most times it may be asked in one turn.
 */
export function QuestionEdgeView({ data, markerStart, markerEnd }: EdgeProps<QuestionEdge>) {
  if (data === undefined) {
    return null;
  }

  const { label, task, times } = data;

  return (
    <>
      <BaseEdge
        path={pathThrough(data.points)}
        style={{ stroke: questionColor, strokeDasharray: "6 4" }}
        {...(markerStart === undefined ? {} : { markerStart })}
        {...(markerEnd === undefined ? {} : { markerEnd })}
      />
      <EdgeLabelRenderer>
        <div
          title={m.workflows_question_title({ task, times })}
          style={{ transform: `translate(-50%, -50%) translate(${label.x}px, ${label.y}px)` }}
          className="nodrag nopan pointer-events-auto absolute rounded-sm bg-background/90 px-1 text-xs font-semibold text-graph-question"
        >
          {m.workflows_question_times({ times })}
        </div>
      </EdgeLabelRenderer>
    </>
  );
}
