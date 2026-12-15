The pull request of the branch {{run.branch}} of {{run.repo}} is ready, at {{run.head}}. Ask the maintainer with
`needs_decision` whether to merge it, in {{run.language}}, with its link and what to know before the merge.

- Yes: merge it as the repository does, and delete its branch on the forge.
- A change is wanted: report it as a `high` `finding`.
- Its head moved, or its CI, its threads or a conflict now keep it from the merge: merge nothing, and report
  `nothing_to_do`. It will be looked at again.
- Anything else blocks the merge, or it moved at each of the earlier tries: ask what to do.

The earlier tries: {{reports.filter(r, r.task == 'merge')}}
