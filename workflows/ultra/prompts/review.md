Review the branch {{run.branch}} of {{run.repo}} against main, for the issue #{{run.subject}}: run the skill
`code-review high {{run.worktree}}`, then check that the branch does what the issue asks.

Change nothing in the worktree: try things in {{run.scratch}}. Check each point in the code, and drop those that are
false.

- `high`: it must be fixed before the merge, such as a bug. `low`: the rest.
- What the maintainer settled is not a finding: {{said}}

The earlier reviews: {{reviews}}

What the fixes since did, and the advice they followed: {{reports.filter(r, r.task in ['fix', 'study', 'stuck'])}}

A finding that is still there keeps its `id`, and a new one takes a new `id`.

For each `high`, write its `root`: the fix that would have prevented it, beyond the line where it shows, such as a rule
of the design that the code does not keep. A fix of the line alone is no root. Then compare it with the `root` of each
earlier `high`, and with what the earlier fixes changed, and set `again`:

- the same bug: to its `id`;
- the same root, or a bug that the fix of an earlier one caused: to the `id` of the first `high` of that root, even in
  another file and with another symptom. Two bugs that look alike, such as two missing tests, do not share a root by
  that alone.

Questions: in {{run.language}}.
