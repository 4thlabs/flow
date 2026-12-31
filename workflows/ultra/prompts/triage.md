The last look at the branch {{run.branch}} of {{run.repo}}, a review or its pull request, found these `high` findings:

{{to_fix.filter(p, p.severity == 'high')}}

Say whether one of them is of the family of a `high` found before, by a review or by the pull request: the same bug,
still there or back, or another bug of the same root. Read the code in {{run.worktree}}, and change nothing there.

What the earlier looks found, the reviews and the pull request, such as its red jobs, is in the journal of the run:
read it with the tool `task_journal`, `points` set to `["finding"]`, and compare with their `high` findings.

What the last fix did, and the last advice, from a study or from the maintainer:
{{[last.fix, last.study, last.stuck].filter(r, r.n > 0)}}

The rest of the run, each report and each answer, is in its journal: read it with the tool `task_journal`, its index
first.

Find the root of each `high`: the fix that would have prevented it, beyond the line where it shows, such as a rule of
the design that the code does not keep. A fix of the line alone is no root. Then compare it with the root of each
earlier `high`, and with what the earlier fixes changed:

- the same root is a family, even in another file and with another symptom, and so is a bug that the fix of an earlier
  one caused;
- a job that is red again is a family when it fails for the same root, not because it is the same job;
- two bugs that look alike, such as two missing tests, do not share a root by that alone.

Give a `family` point for each family, with its root and the `id` of each finding of it, the earlier ones too. Give
none when there is none: the findings are then fixed as they are, or left to the maintainer.

Questions: in {{run.language}}.
