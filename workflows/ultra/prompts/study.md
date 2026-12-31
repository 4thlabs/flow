The same type of bug came back after its fix, on the branch {{run.branch}} of {{run.repo}}, in {{run.worktree}}. What
the triage of the last look at it, a review or its pull request, found:

{{last.triage.points('family')}}

The `high` findings of that look: {{to_fix.filter(p, p.severity == 'high')}}

What the earlier reviews found: {{all.review.points('finding')}}

What the looks at the pull request found, such as its red jobs: {{all.pr.points('finding')}}

The last options that were put to the maintainer, when the run did not converge: {{last.stuck}}

What the maintainer said: {{all.maintainer}}. Keep within what they decided.

The rest of the run, each report and each answer, is in its journal: read it with the tool `task_journal`, its index
first.

Find the one cause behind these bugs, and every place it touches. Prove it with an experiment in {{run.scratch}}, and
change nothing in the worktree. Then choose the simplest design that removes it: `summary` tells the developer what to
build.

Questions: in {{run.language}}.
