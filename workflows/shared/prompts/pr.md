Push the branch {{run.branch}} of {{run.repo}}, from {{run.worktree}}, and open its pull request to main, or update it.
First take the commits that the branch has on the forge and not in the worktree, such as those of the maintainer, by
a rebase on it: a push loses none. After a rebase, push with `--force-with-lease`. Change no code.

The title of the pull request is the first line of this, and its description the rest:

{{last.code.summary}}

The description then says what each review found, what was fixed, each `departure` and `follow_up`, and the points
left open. The maintainer reads it before the merge. Open no issue for them.

- What the reviews found: {{all.review.points('finding')}}
- What was fixed: {{all.fix.points('fixed')}}
- What each fix did, as the maintainer may have asked for more than a finding: {{all.fix.map(r, r.summary)}}
- Each `departure`: {{(all.code + all.fix).points('departure')}}
- Each `follow_up`: {{(all.code + all.review + all.fix).points('follow_up')}}
- The points left open: {{left}}

Also:

- Name the issue of the brief, when it names one: `Closes #12` when the branch does all of it, else `Refs #12`, and
  `Refs 4thlabs/api#12` for one of another repository. The brief: {{run.brief}}
- Post each `answer` that is not posted yet in its thread, and resolve the thread:
  {{all.fix.points('answer')}}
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
look at the pull request took yet: {{(all.review + all.pr).points('finding').map(p, p.id)}}

When nothing keeps it from its merge, the run ends, and the maintainer is sent your `summary` alone: give the link of the
pull request, then each `departure`, each `follow_up` and each point left open, in a line each.

Questions: in {{run.language}}.
