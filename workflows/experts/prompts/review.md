Review the branch {{run.branch}} of {{run.repo}} against main: run the skill `code-review high {{run.worktree}}`, then
check that the branch does what this asks, with the issue that it names, if any:

{{run.brief}}

Change nothing in the worktree: try things in {{run.scratch}}. Check each point in the code, and drop those that are
false. It is the only review.

- `high`: it must be fixed before the merge, such as a bug. `medium`: it weakens the code without breaking it, such as
  a missing test. `low`: the rest, such as a matter of form.
- What the maintainer settled is not a finding: {{all.maintainer}}
- Nothing that the developer was advised in this run is a finding either, unless the code does not do it, or it breaks
  what is asked, and a later advice replaces an earlier one on the same subject. The last of each expert:
  {{[last.architect, last.security].filter(r, r.n > 0).map(r, r.summary)}}
  Before you report a choice that an expert may have made, read the earlier ones in the journal: the entries of the
  tasks `architect` and `security`.
- A flaw that the specialist of security found is still one when the code still has it, with its `id`:
  {{all.security.points('finding')}}

A new finding leaves its `id` out: flow gives it.

The rest of the run, each report and each answer, is in its journal: read it with the tool `task_journal`, its index
first.

Questions: in {{run.language}}.
