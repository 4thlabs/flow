Push the branch {{run.branch}} of {{run.repo}}, from {{run.worktree}}, and open its pull request to main, or update it.
After a rebase, push with `--force-with-lease`. Change no code.

What the developer did: {{reports.filter(r, r.task in ['code', 'fix'])}}

- The title and the description are in the `summary` of `code`. Add each `departure` and `follow_up`,
  `Closes #{{run.subject}}`, and these points left open: {{left}}
- Post each `answer` that is not posted yet in its thread, and resolve the thread.
- A bare `@name` notifies that person: write none by accident.

What the maintainer said, such as when they sent the run here: {{said}}

Then wait until the CI has ended, and the review of a bot when the repository has one. Report what keeps the pull request
from its merge, each as a `finding`:

| What | `where` | `detail` | `severity` |
| --- | --- | --- | --- |
| a conflict with main | `conflict` | the files | `high` |
| a red job | `ci <job>` | its failed log | `high` |
| an open thread | `thread <id>` | its comments | `low` for a question or a matter of form, else `high` |

Questions: in {{run.language}}.
