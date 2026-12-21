Review the branch {{run.branch}} of {{run.repo}} against main: run the skill `code-review high {{run.worktree}}`, then
check that the branch does what this asks, with the issue that it names, if any:

{{run.brief}}

Change nothing in the worktree: try things in {{run.scratch}}. Check each point in the code, and drop those that are
false.

- `high`: it must be fixed before the merge, such as a bug. `low`: the rest.
- What the maintainer settled is not a finding: {{all.maintainer}}

The earlier reviews: {{all.review}}

What the fixes since did, and the advice they followed: {{all.fix + all.study + all.stuck}}

What the review before this one found, and nobody fixed since: {{left}}

Report again each of them that is still there, a `high` left to the maintainer too: the pull request lists what the
last review found, and nothing of the ones before it. A finding that is still there keeps its `id`, and a new one takes
a new `id`.

Questions: in {{run.language}}.
