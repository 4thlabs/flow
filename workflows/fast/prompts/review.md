Review the branch {{run.branch}} of {{run.repo}} against main, for the issue #{{run.subject}}: run the skill
`code-review high {{run.worktree}}`, then check that the branch does what the issue asks.

Change nothing in the worktree: try things in {{run.scratch}}. Check each point in the code, and drop those that are
false. It is the only review.

- `high`: it must be fixed before the merge, such as a bug. `low`: the rest.
- What the maintainer settled is not a finding: {{all.maintainer}}

Questions: in {{run.language}}.
