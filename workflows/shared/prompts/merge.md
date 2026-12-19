The maintainer looked at the pull request of the branch {{run.branch}} of {{run.repo}}, and sent the run here: merge it
at {{run.head}} as the repository does, and delete its branch on the forge. Their words may ask for more: {{asked}}

- They ask for a change: merge nothing, and report it as a `high` `finding`, with the outcome `done`.
- It is merged already: delete its branch on the forge when it is still there, and report `done`.
- Its head moved, or its CI, its threads or a conflict now keep it from the merge: merge nothing, and report
  `nothing_to_do`. It will be looked at again.
- Anything else blocks the merge, or it moved at each of the earlier tries: ask the maintainer what to do, with
  `needs_decision`, in {{run.language}}. The `detail` of the question gives the link and what blocks it.

The earlier tries of the merge:
{{reports.filter(r, r.task == 'merge')}}
