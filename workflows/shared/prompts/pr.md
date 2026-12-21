Push the branch {{run.branch}} of {{run.repo}}, from {{run.worktree}}, and open its pull request to main, or update it.
First take the commits that the branch has on the forge and not in the worktree, such as those of the maintainer, by
a rebase on it: a push loses none. After a rebase, push with `--force-with-lease`. Change no code.

What the developer did: {{all.code + all.fix}}

What the reviews found: {{all.review}}

- The title and the description are in the `summary` of `code`. Add what each review found and what was fixed, each
  `departure` and `follow_up`, and these points left open: {{left}}. The maintainer reads it before the merge. Open no
  issue for them.
- Name the issue of the brief, when it names one: `Closes #12` when the branch does all of it, else `Refs #12`, and
  `Refs 4thlabs/api#12` for one of another repository. The brief: {{run.brief}}
- Post each `answer` that is not posted yet in its thread, and resolve the thread.
- A bare `@name` notifies that person: write none by accident.

Then wait until the CI has ended, and the review of a bot when the repository has one. Report what keeps the pull request
from its merge, each as a `finding`:

| What | `where` | `detail` | `severity` |
| --- | --- | --- | --- |
| a conflict with main | `conflict` | the files | `high` |
| a red job | `ci <job>` | its failed log | `high` |
| an open thread | `thread <id>` | its comments | `low` for a question or a matter of form, else `high` |

When nothing keeps it from its merge, the run ends, and the maintainer is sent your `summary` alone: give the link of the
pull request, then each `departure`, each `follow_up` and each point left open, in a line each.

Questions: in {{run.language}}.
