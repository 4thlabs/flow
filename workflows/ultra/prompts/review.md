Review the branch {{run.branch}} of {{run.repo}} against main: run the skill `code-review high {{run.worktree}}`, then
check that the branch does what this asks, with the issue that it names, if any:

{{run.brief}}

Change nothing in the worktree: try things in {{run.scratch}}. Check each point in the code, and drop those that are
false.

- `high`: it must be fixed before the merge, such as a bug. `medium`: it weakens the code without breaking it, such as
  a missing test. `low`: the rest, such as a matter of form.
- What the maintainer settled is not a finding: {{all.maintainer}}

What the last look at the branch found, a review or its pull request: {{to_fix}}

What the last fix since the last review did, which you check, a conflict with main too:
{{[last.fix].filter(r, r.n > last.review.n)}}. The fixes before it since the last review are in the journal of the
run: read them with the tool `task_journal`, its index first.

What the last review found, and nobody fixed since: {{left}}

What the developer did not take of a finding since the last review, and why:
{{(all.code + all.fix).since(last.review).points('departure')}}. The earlier departures are in the journal: read them
with `task_journal`, `points` set to `["departure"]`.

The last advice it followed, from a study or from the maintainer: {{[last.study, last.stuck].filter(r, r.n > 0)}}

Check again each finding of the last look and of the last review, and report it when it is still there, a `high` left
to the maintainer too: the pull request lists what the last review found, and nothing of the ones before it. A reason
that shows a finding was false settles it, and so does the maintainer's word or the advice above; a reason that only
declines it does not. Whether a bug comes back is not yours to say: a triage compares the reviews.

A finding of the pull request, such as a red job or a thread, is checked again by the next look at it, once the fix is
pushed: check only that the fix mends its cause in the code, and report what is wrong there, not the finding again.

A finding that is still there keeps its `id`. A new one leaves its `id` out: flow gives it.

Questions: in {{run.language}}.
