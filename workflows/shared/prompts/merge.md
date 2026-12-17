The pull request of the branch {{run.branch}} of {{run.repo}} is ready, at {{run.head}}. Ask the maintainer with
`needs_decision` whether to merge it, in {{run.language}}.

The `detail` of the question is a short report, all they read before they decide: the link, what changes, what each review
found and what was fixed, then each point left open, `departure` and `follow_up`, or that there is none.

- Yes: merge it as the repository does, and delete its branch on the forge.
- A change is wanted: report it as a `high` `finding`.
- Its head moved, or its CI, its threads or a conflict now keep it from the merge: merge nothing, and report
  `nothing_to_do`. It will be looked at again.
- Anything else blocks the merge, or it moved at each of the earlier tries: ask what to do.

Left open: {{left}}

What the maintainer said, such as when they sent the run here: {{said}}

The reports, with the earlier tries of the merge:
{{reports.filter(r, r.task in ['code', 'review', 'fix', 'follow_up_issues', 'merge'])}}
