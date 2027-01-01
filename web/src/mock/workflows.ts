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
  tasks: [
    { name: "code", agent: "dev", asks: [] },
    { name: "fix", agent: "dev", asks: [] },
    { name: "review", agent: "general", asks: [] },
  ],
  agents: [
    { name: "dev", cli: "claude", model: "opus", effort: "high", stateless: false },
    { name: "general", cli: "claude", model: "sonnet", effort: "medium", stateless: true },
  ],
  lets: [{ name: "highs", expression: "report.points.filter(p, p.severity == 'high')" }],
  points: [],
};

/**
 * A workflow whose lead asks other tasks while the run stays at its state: `code` 3 times, `advise` twice, and `check`,
 * the task of a state, once.
 */
export const asking: WorkflowDetail = {
  name: "asking",
  description: "Leads, and asks.",
  first: "Lead",
  states: [
    {
      name: "Check",
      task: "check",
      agent: "general",
      next: [
        { id: "C1", if: "size(highs) == 0", to: "End" },
        { id: "C2", to: "Lead" },
      ],
    },
    { name: "End", next: [] },
    { name: "Lead", task: "lead", agent: "lead", next: [{ id: "L1", to: "Check" }] },
  ],
  tasks: [
    { name: "advise", agent: "sage", asks: [], about: "A choice of design." },
    { name: "check", agent: "general", asks: [] },
    { name: "code", agent: "dev", asks: [], about: "A part of the work, to code." },
    {
      name: "lead",
      agent: "lead",
      asks: [
        { task: "advise", times: 2 },
        { task: "check", times: 1 },
        { task: "code", times: 3 },
      ],
    },
  ],
  agents: [
    { name: "dev", cli: "claude", model: "opus", effort: "high", stateless: false },
    { name: "general", cli: "claude", model: "sonnet", effort: "medium", stateless: true },
    { name: "lead", cli: "claude", model: "opus", effort: "max", stateless: false },
    { name: "sage", cli: "claude", model: "opus", effort: "high", stateless: true },
  ],
  lets: [{ name: "highs", expression: "report.points.filter(p, p.severity == 'high')" }],
  points: [],
};
