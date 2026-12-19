Fix these findings on the branch {{run.branch}} of {{run.repo}}, in {{run.worktree}}:

{{to_fix}}

What you did before, as your conversation may be new: {{reports.filter(r, r.task in ['code', 'fix'])}}

What to do about them, from a study or from the maintainer, if any: {{advice}}

What the maintainer said: {{said}}

- Give each finding a `fixed` point, or a `departure` with its `id` when you do not take it.
- `conflict`: rebase on main.
- `thread <id>`: give an `answer` too. It is posted for you.

Run the checks of the repository, and commit.

Questions: in {{run.language}}.
