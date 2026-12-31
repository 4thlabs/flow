Fix these findings on the branch {{run.branch}} of {{run.repo}}, in {{run.worktree}}:

{{to_fix}}

What the last review found and nobody fixed since: {{left}}

Those that are not in the list above are left to the maintainer: fix one only when they ask for it.

What you did last: {{run.stateless ? latest(last.code, last.fix) : 'it is in your conversation'}}

The rest of the run, each report and each answer, is in its journal: read it with the tool `task_journal`, its index
first.

What to do about them, from a study or from the maintainer, if any: {{advice}}

What the maintainer said{{run.stateless ? '' : ' since your last report'}}: {{run.stateless ? all.maintainer : all.maintainer.since(latest(last.code, last.fix))}}

- Give each finding a `fixed` point, or a `departure` with its `id` when you do not take it.
- `conflict`: rebase on main.
- `thread <id>`: give an `answer` too. It is posted for you.

Run the checks of the repository, and commit.

Questions: in {{run.language}}.
