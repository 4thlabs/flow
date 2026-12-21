The same type of bug came back after its fix, on the branch {{run.branch}} of {{run.repo}}, in {{run.worktree}}. What
the triage of the last review found:

{{last.triage.points('family')}}

The `high` findings of that review, still open: {{open_highs}}

The earlier reviews: {{all.review}}

What the maintainer said: {{all.maintainer}}

Find the one cause behind these bugs, and every place it touches. Prove it with an experiment in {{run.scratch}}, and
change nothing in the worktree. Then choose the simplest design that removes it: `summary` tells the developer what to
build.

Questions: in {{run.language}}.
