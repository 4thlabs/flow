Push the branch {{run.branch}} of {{run.repo}}, from {{run.worktree}}, and open its pull request to main, or update it.
First take the commits that the branch has on the forge and not in the worktree, such as those of the maintainer, by
a rebase on it: a push loses none. After a rebase, push with `--force-with-lease`. Change no code.

What the developer did: {{reports.filter(r, r.task in ['code', 'fix'])}}

What the reviews found, and the issues opened for what is left: {{reports.filter(r, r.task in ['review', 'follow_up_issues'])}}

- The title and the description are in the `summary` of `code`. Add what each review found and what was fixed, the issues
  opened for what is left, each `departure` and `follow_up`, `Closes #{{run.subject}}`, and these points left open: {{left}}. The maintainer reads it
  before they send the run to its merge.
- Post each `answer` that is not posted yet in its thread, and resolve the thread.
- A bare `@name` notifies that person: write none by accident.

Then wait until the CI has ended, and the review of a bot when the repository has one. Report what keeps the pull request
from its merge, each as a `finding`:

| What | `where` | `detail` | `severity` |
| --- | --- | --- | --- |
| a conflict with main | `conflict` | the files | `high` |
| a red job | `ci <job>` | its failed log | `high` |
| an open thread | `thread <id>` | its comments | `low` for a question or a matter of form, else `high` |

Questions: in {{run.language}}.
