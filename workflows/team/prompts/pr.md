Push the branch {{run.branch}} of {{run.repo}}, from {{run.worktree}}, and open its pull request to main, or update it.
First take the commits that the branch has on the forge and not in the worktree, such as those of the maintainer, by
a rebase on it: a push loses none. After a rebase, push with `--force-with-lease`. Change no code.

The title of the pull request is the first line of this, and its description the rest:

{{last.lead.summary}}

The description then says what the reviews found, each `departure` and `follow_up`, and the points left open. The
maintainer reads it before the merge. Open no issue for them.

- What the reviews found: {{all.review.points('finding')}}
- Each `departure`: {{(all.lead + all.code).points('departure')}}
- Each `follow_up`: {{(all.lead + all.code + all.architect + all.review).points('follow_up')}}
- The points left open, what the last review found, which read the last commit: {{last.review.points('finding')}}

Also:

- Name the issue of the brief, when it names one: `Closes #12` when the branch does all of it, else `Refs #12`, and
  `Refs 4thlabs/api#12` for one of another repository. The brief: {{run.brief}}
- Post each `answer` that is not posted yet in its thread, and resolve the thread: {{all.lead.points('answer')}}
- A bare `@name` notifies that person: write none by accident.

Then wait until the CI has ended, and the review of a bot when the repository has one. Report what keeps the pull request
from its merge, each as a `finding`:

| What | `where` | `detail` | `severity` |
| --- | --- | --- | --- |
| a conflict with main | `conflict` | the files | `medium`: a rebase mends it, and the CI checks it |
| a red job | `ci <job>` | the part of its failed log that shows why it failed, its error and some lines around it: never the whole log | `high` |
| an open thread | `thread <id>` | its comments | `low` for a question or a matter of form, else `high` |

What the last look at the pull request found, by `id` and `where`:
{{last.pr.points('finding').map(p, p.id + ' ' + p.where)}}

One that is still there keeps its `id`, such as a job that is red again. A new one takes an `id` that no review nor
look at the pull request took yet: {{taken}}

When nothing keeps it from its merge, the run ends, and the maintainer is sent your `summary` alone: give the link of the
pull request, then each `departure`, each `follow_up` and each point left open, in a line each.

Questions: in {{run.language}}.
