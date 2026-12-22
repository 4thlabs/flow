Review the branch {{run.branch}} of {{run.repo}} against main: run the skill `code-review high {{run.worktree}}`, then
check that the branch does what this asks, with the issue that it names, if any:

{{run.brief}}

Change nothing in the worktree: try things in {{run.scratch}}. Check each point in the code, and drop those that are
false. It is the only review.

- `high`: it must be fixed before the merge, such as a bug. `medium`: it weakens the code without breaking it, such as
  a missing test. `low`: the rest, such as a matter of form.
- What the maintainer settled is not a finding: {{all.maintainer}}
- What the developer was advised is not a finding either, unless the code does not do it, or it breaks what is asked:
  {{(all.architect + all.security).map(r, r.summary)}}
- A flaw that the specialist of security found is still one when the code still has it, with its `id`:
  {{all.security.points('finding')}}

A new finding takes an `id` that no finding took yet: {{taken}}

Questions: in {{run.language}}.
