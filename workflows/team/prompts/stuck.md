The work on {{run.subject}} of {{run.repo}} does not converge. Its branch is {{run.branch}}, in {{run.worktree}}: change
nothing there. What was asked:

{{run.brief}}

What the last look at the branch found, a review or its pull request, still open: {{look.points('finding')}}

What the pull request found at its last look, when a review came after it: still open until its next look, as a
review checks only that a fix mends their cause: {{pr_open}}

What you answered last: {{run.stateless ? last.stuck : 'it is in your conversation'}}

What the maintainer said: {{all.maintainer}}

The rest of the run, each report and each answer, is in its journal: read it with the tool `task_journal`, its index
first. Read it before you say what keeps failing.

Find what does not work, then always ask the maintainer what to do, in {{run.language}}: what keeps failing, why, and
the options. With the answer, `summary` tells the lead of the work what to do.
