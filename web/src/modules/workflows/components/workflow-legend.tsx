import { Panel } from "@xyflow/react";
import { questionColor } from "#modules/workflows/components/question-edge.tsx";
import { m } from "#paraglide/messages.js";

/** A line of the legend, 40 pixels long, with an arrow at its end, and at its start too when `both`. */
function Sample({ id, color, dashed, both }: { id: string; color: string; dashed: boolean; both: boolean }) {
  const arrow = `url(#legend-${id})`;

  return (
    <svg width="40" height="10" aria-hidden className="shrink-0">
      <defs>
        <marker
          id={`legend-${id}`}
          viewBox="0 0 10 10"
          refX="9"
          refY="5"
          markerWidth="6"
          markerHeight="6"
          orient="auto-start-reverse"
        >
          <path d="M 0 0 L 10 5 L 0 10 z" fill={color} />
        </marker>
      </defs>
      <line
        x1="2"
        y1="5"
        x2="38"
        y2="5"
        stroke={color}
        strokeWidth="1.5"
        strokeDasharray={dashed ? "6 4" : undefined}
        markerEnd={arrow}
        markerStart={both ? arrow : undefined}
      />
    </svg>
  );
}

/** What the two lines of the drawing mean: a way out is taken once, a question goes and comes back. */
export function WorkflowLegend() {
  return (
    <Panel position="top-left" className="flex flex-col gap-1 rounded-md border bg-card/90 px-3 py-2 text-xs shadow-sm">
      <div className="flex items-center gap-2">
        <Sample id="way" color="var(--xy-edge-stroke)" dashed={false} both={false} />
        <span>{m.workflows_legend_way()}</span>
      </div>
      <div className="flex items-center gap-2">
        <Sample id="question" color={questionColor} dashed both />
        <span>{m.workflows_legend_question()}</span>
      </div>
    </Panel>
  );
}
