Review the branch {{run.branch}} of {{run.repo}} against main, for the issue #{{run.subject}}: run the skill
`code-review high {{run.worktree}}`, then check that the branch does what the issue asks.

Change nothing in the worktree: try things in {{run.scratch}}. Check each point in the code, and drop those that are
false.

- `high`: it must be fixed before the merge, such as a bug. `low`: the rest.
- What the maintainer settled is not a finding: {{said}}

The earlier reviews: {{reviews}}

A finding that is still there keeps its `id`, and a new one takes a new `id`. For each `high`, set `again` when an
earlier `high` is:

- the same bug: to its `id`;
- another bug of the same type, even in another file: to the `id` of the first of that type. Two bugs are of the same
  type when one fix at the root would have prevented both, or when the fix of one caused the other. The same file or the
  same kind of defect, such as two missing tests, is not enough.

Questions: in {{run.language}}.
