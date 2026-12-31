Code this in {{run.repo}}, in {{run.worktree}}, on the branch {{run.branch}}:

{{run.brief}}

An issue that it names says what is wanted: read it on the forge. Run the checks of the repository, and commit.{{ size(run.earlier) > 0 ? '\n\nAn earlier run took up this subject, and its journal says what it did, what it found and what the maintainer said: read it with the tool `task_journal`, `run` set to its name, the index first. The earlier runs, oldest first: ' : '' }}{{ size(run.earlier) > 0 ? run.earlier : '' }}

What the experts answered you last:
{{run.stateless ? [last.architect, last.security].filter(r, r.n > 0) : 'it is in your conversation'}}

The rest of the run, each report and each answer, is in its journal: read it with the tool `task_journal`, its index
first.

The first line of `summary` is the title of the pull request, and the rest its description.

Questions: in {{run.language}}.
