import type { WorkflowDetail } from "#libs/api";

/** A small workflow, as flow gives it: a review that loops back to a fix, and an end. */
export const reviewed: WorkflowDetail = {
  name: "reviewed",
  description: "Codes, then reviews.",
  first: "Dev",
  states: [
    { name: "Dev", task: "code", agent: "dev", next: [{ id: "D1", to: "Review" }] },
    { name: "End", next: [] },
    { name: "Fix", task: "fix", agent: "dev", next: [{ id: "F1", to: "Review" }] },
    {
      name: "Review",
      task: "review",
      agent: "general",
      next: [
        { id: "R1", if: "size(highs) == 0", to: "End" },
        { id: "R2", to: "Fix" },
      ],
    },
  ],
  lets: [{ name: "highs", expression: "report.points.filter(p, p.severity == 'high')" }],
};
