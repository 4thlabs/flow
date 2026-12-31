Review the branch {{run.branch}} of {{run.repo}} against main: run the skill `code-review high {{run.worktree}}`, then
check that the branch does what this asks, with the issue that it names, if any:

{{run.brief}}

Change nothing in the worktree: try things in {{run.scratch}}. Check each point in the code, and drop those that are
false. Review all that the branch has committed: a change outside a commit is not reviewed, and `summary` says it.

When the lead of the work asks you, its question below says where to look first, and what is still to come: a part
that is to come is no finding. Else the work is done, and what it lacks is a finding.

- `high`: it must be fixed before the merge, such as a bug. `medium`: it weakens the code without breaking it, such as
  a missing test. `low`: the rest, such as a matter of form.
- What the maintainer settled is not a finding: {{all.maintainer}}
- No design that the architect gave in this run is a finding either, unless it breaks what is asked, and a later one
  replaces an earlier one on the same subject. The last: {{last.architect.summary}}
  Before you report a choice of design, read the earlier ones in the journal: the entries of the task `architect`.

The rest of the run, each report and each answer, is in its journal: read it with the tool `task_journal`, its index
first.

What the last look at the branch found, a review or its pull request: {{look.points('finding')}}

What the lead and the developer did not take of a finding of the last look, and why:
{{(all.lead + all.code).since(look).points('departure')}}. Their earlier departures are in the journal: read them with
`task_journal`, `points` set to `["departure"]`.

Report each finding of the last look that is still there, with its `id`. A reason that shows a finding was false
settles it, and so does the maintainer's word; a reason that only declines it does not. A new finding leaves its `id`
out: flow gives it.

A finding of the pull request, such as a red job or a thread, is checked again by the next look at it, once the fix is
pushed: check only that the fix mends its cause in the code, and report what is wrong there, not the finding again.

Questions: in {{run.language}}.
