# flow: workflows as data, with no Rust to write

How a workflow of flow is written, how flow runs it, and why it is so.

## The goal

Write or change a workflow, guards included, without writing Rust. The engine is written once, and names no workflow,
state, task or guard.

## The decisions

1. **A guard is a [CEL](https://cel.dev) expression**, in the workflow's file. flow evaluates it, with no model. CEL has
   no side effect, always ends, and gives the same result for the same data.
2. **Guards are read in order: the first line that holds is taken**, and the last line has no guard. No case is left out,
   and a guard does not repeat the negation of the ones above. The cost: moving a line can change the loop.
3. **flow keeps the memory of a run, and a guard reads it, and nothing else**: the report that comes, the one before
   it, the last report of each task and all of them, and the maintainer's messages. flow rebuilds it from the journal,
   which stays the only truth, and a workflow writes none. See "The memory".
4. **`[let]` names an expression**, to use it again. It is flow's, not CEL's: see "The let expressions".
5. **flow validates a report when it arrives**, through an MCP tool: a wrong one is refused at once, with its problems,
   and the agent mends it. Beyond its form, flow checks what only it knows, such as `head`, the worktree's `HEAD`, and
   its points against the kinds that the workflow declares: see "The kinds of points". The rest is the workflow's, in
   the rules of its kinds: see "The rules of a point".
6. **flow manages the pull request itself, behind the traits `Forge` and `SourceControl`**, as it reaches the agents
   through `Runner`: it brings the branch onto its base and publishes it, opens or updates the pull request, waits for
   its CI and for the review of a bot, answers the threads, and waits for the merge, which stays the user's: flow never
   merges. The engine, the contract, the workflows, the prompts and the UI name no forge and no git: only an
   implementation of a trait knows one. The forge task is an addition that nothing requires: a workflow with no forge
   task, its settings and its runs work as before, with not one line to change, and an agent may push and open the pull
   request, with a program or a skill. With no forge task, flow asks nothing of a forge and refuses nothing for one:
   settings with no `[forges]`, a missing token and an unknown host are fine. `owner/name` names the repository that it
   named before, and the runs kept before open and go on. See "The forge".
7. **Only an agent asks a question**, with a `needs_decision` report to the maintainer, or a `needs_answer` report to
   another task of its workflow. flow writes none: it passes the question, and the answer to the agent. See "The
   maintainer" and "A question to another task".
8. **flow fills the prompts**, and what is between `{{` and `}}` is CEL too: see "The prompts".
9. **There is no judge.** A choice that takes a model is a task like another: an agent reads, and its report says. A
   guard then reads its outcome or its points.
10. **An MCP tool is a route of the contract**, declared with [quoll](https://github.com/4thlabs/quoll) in `flow-api`,
    which serves it as a tool. flow has no MCP code of its own.
11. **The routes of the runs take a token, and a UI acts through them as the session of the user does.** One api,
    `Api`, holds them, in the group `Runs`, with `#[auth(Bearer)]`: the UI calls them over HTTP, and the session over
    MCP, with one handler for each. The settings hold the hash of the token. The tools of the agents and the hooks take
    none, as their agents can run any command. The workflows only read, and the page of a browser reads them with no
    token. See "The tools" and "The page".

## The file

A workflow is a folder of the folder of workflows, the one that `workflows` names in the settings: its name is the
workflow's. Any other folder of workflows works the same, and flow depends on no workflow.

```text
workflows/
  shared/               what several workflows use, as it has no `workflow.toml`: the rules of the agents, prompts
  <name>/workflow.toml  the workflow
  <name>/cases.toml     its cases, for `flow test`
  <name>/prompts/       its prompts
```

The paths of `prompt` and of `system` start from the folder of the workflow.

| Key | What it is |
| --- | --- |
| `description` | what the workflow is for, in a sentence: the maintainer's session chooses by it |
| `first` | the state where a run starts |
| `[agents]` | for each one, `cli` (`claude`, the only one), `model` and `effort` (`low`, `medium`, `high`, `xhigh` or `max`). `stateless`, a new conversation for each task, is true when left out. `system`, the files added to its system prompt, can be left out |
| `[tasks]` | for each one, `prompt`, its file, and `agent`; or `forge`, the file of its text, for a forge task, which flow does with no agent: see "The forge task". `asks`, the tasks that its agent may ask and how many times in one of its turns, as `{ check = 2 }`, and `about`, what the task is for, to a task that may ask it, can be left out: see "A question to another task" |
| `[let]` | a name for each expression. It can be left out |
| `[points.X]` | a kind of point of its reports: `about`, what it is, `keys`, and `check`, its rules. See "The kinds of points". It can be left out, for a workflow whose reports have none but `question` |
| `[state.X]` | `do`, its task, and `next`, its lines. With neither, the state ends the run |
| a line of `next` | `id`, `if`, the guard, and `to`, a state |

flow reads the whole workflow when a run is put in the queue, and again when flow starts. It refuses:

- an unknown key, and a state, a task, an agent or a file that does not exist;
- a state with only one of `do` and `next`, and an `id` used twice;
- a last line of `next` with an `if`, and another line without one;
- a `let` that uses itself, or has the name of something else, such as `report`;
- a task called `maintainer`: `last.maintainer` is theirs;
- a task with `forge` and `agent`, `prompt`, `asks` or `about`, a task whose `asks` names a forge task, and, in a
  workflow that has a forge task, an agent called `flow`, whose `from` would be flow's;
- in `asks`, a task that does not exist, one that has `asks` itself, one of the same agent, and 0 times;
- an `about` on a task that no task asks, and an empty one;
- a name, a function or a key that does not exist, in a guard, a `let`, a rule or a prompt, such as `last.x` for a task
  `x` that the workflow does not have. A point has the keys of every kind, and `kind`;
- a kind of `r.points('a', 'b')` that the workflow does not declare, whatever its place, and a kind that is not a
  literal text;
- `since` of what is neither a report nor a message, `latest` of what is neither that nor a list of them, and `points`
  of what is no report, nor a list of them. CEL selects no key in a list: flow refuses `xs.points` there, and its
  points are `xs.points()`;
- a key of `[points]` whose form is wrong, a kind `question` or a key `kind`, which are flow's own, and, in a workflow
  that has a forge task, a kind `blocker` or `reply`;
- a guard or a rule that cannot give true or false.

- **An agent is added only when its model, its effort, its system prompt or its `stateless` must differ.** What
  differs between two tasks is in their prompts. A `stateless` agent has a new conversation for each task: a check then
  never comes from the one who wrote.
- **A text says only what an agent would get wrong without it.** It does not repeat the rules of the repository, which
  the agent reads, nor the form of a report, which the tool that takes it gives.

A state that no line reaches is valid, as the maintainer can send a run there: see "A run sent to a state". A run that
ended may be at a state that its workflow no longer has: flow keeps it all the same, and checks only the state where the
maintainer sends it.

## The journal

One entry per report of an agent, per message of the maintainer, and per conversation of an agent that was lost,
numbered by `n`. An agent never writes it: flow does.

```json
{"n": 2, "from": "reader", "at": "2026-12-23T10:04:05Z", "report": {"task": "check", "outcome": "done", "head": "3e03...", "points": []}}
{"n": 3, "from": "maintainer", "at": "2026-12-23T10:06:12Z", "to": "writer", "words": "Drop this paragraph."}
{"n": 4, "from": "maintainer", "at": "2026-12-23T10:09:40Z", "answers": "reader", "words": "Keep the old title."}
{"n": 5, "from": "maintainer", "at": "2026-12-23T10:15:02Z", "state": "Check", "words": "Check it again, the last change missed the point."}
{"n": 6, "from": "writer", "at": "2026-12-23T10:21:37Z", "report": {"task": "write", "outcome": "needs_answer", "head": "3e03...", "points": [{"kind": "question", "to": "check", "text": "..."}]}}
{"n": 7, "from": "reader", "at": "2026-12-23T10:24:18Z", "answers": "writer", "report": {"task": "check", "outcome": "done", "head": "3e03...", "points": []}}
{"n": 8, "from": "writer", "at": "2026-12-23T11:02:51Z", "why": "the agent did not start: it ended at once: ..."}
{"n": 9, "from": "flow", "at": "2026-12-23T11:40:10Z", "report": {"task": "publish", "outcome": "done", "head": "5b1d...", "summary": "https://forge.example.com/owner/name/pulls/7: the check test is red.", "points": [{"kind": "blocker", "id": "B1", "on": "check", "name": "test", "text": "The check test failed.", "detail": "..."}]}}
```

An entry has `n`, `from`, the name of an agent, `maintainer`, or `flow` for the report of a forge task, `at`, then a
`report`, `words` or `why`. `at` is the time flow wrote the entry, in UTC, to the second. An older journal has none. It
is only shown: it is not in the memory, and no guard reads it. A message has `to` when the maintainer speaks first,
`answers` when it answers the question of an agent, or `state` when it sends the run to that state. Its `words` are then
empty when the maintainer said none. A report has `answers` too when it answers the question of an agent: see "A
question to another task". An entry `why` says that the conversation of the agent `from` was lost, and a new one began:
`why` is what the runner said, see "The run". The memory does not have it.

No expression reads it: flow rebuilds from it the memory of the run, which they read.

An agent reads the journal of its run with `task_journal`, in parts, as the maintainer does with `runs_journal`, and
the journal of another run too: see "The tools".

`runs_journal` gives it as it is, of a run under way, ended, or of `cleaned/`, in the same parts as `task_journal`.
With `points`, a list of kinds of points such as `["question", "finding"]`, it gives only the reports that hold a point
of one of these kinds, in order, each once, with its points of those kinds only, in their own order: the messages are
left out. An empty list is no filter, as when `points` is left out.

What flow needs to go on after a stop, such as the task under way and its terminal, is kept apart: no guard sees it.

## The memory

flow keeps the memory of a run, and a workflow writes none. flow builds it from the journal, entry by entry, for a
guard, a prompt or a report that comes: what it keeps is derived from the entries alone. A run builds it from the first
entry at each of these, which come once in a turn of an agent. The simulation, which decides far more often, keeps one
memory for each run, which takes only the entries that came since, and reads again from its first entry a journal
shorter than the one it followed. So the memory holds nothing that the journal does not say, and a change of the
workflow, a stop or a case of `cases.toml` reads it the same. Expressions read it under these names:

| Name | What it is |
| --- | --- |
| `report` | the report of the task of the state: the one that comes, for a guard or a rule. A prompt does not read it, as it has not come |
| `previous` | the report that led the run to the state: the one before `report`, or none when the maintainer sent the run there since |
| `last.<task>` | the last report of a task of the workflow, or an empty one when there is none |
| `all.<task>` | every report of a task, in order |
| `last.maintainer`, `all.maintainer` | the last message of the maintainer and all of them, each with `n`, `words`, and `to`, `answers` or `state`; the last is `n` 0 when there is none |
| `r.points('a', 'b')` | the points of one kind or more of the report `r`, in its order, as `report.points('finding')`: `r.points` and `r.points()` give them all |
| `xs.points('a', 'b')` | the points of one kind or more of every report of the list `xs`, in the order of the journal: report by report, and in each its own order, not kind by kind, as `all.check.points('finding', 'response')`. `xs.points()` gives them all |
| `xs.since(r)` | those of `xs`, a list of reports or of messages, that came after `r`, a report or a message: their `n` is greater |
| `latest(a, b)` | the one of these reports or messages that came last: the greatest `n`. A list gives each of its entries, as `latest(all.maintainer.filter(m, has(m.state)))` |

- **A report has the `n` of its entry**, and an empty one has `n` 0, no task and no point. "Since" compares them: the
  maintainer spoke since the last check when `last.maintainer.n > last.check.n`, and the writes since the last check
  are `all.write.since(last.check)`: all of them when there is no check yet, as its `n` is 0.
- **`latest` gives the first of those that have the same `n`**, as two empty ones do, and an empty one when it has no
  entry, as of an empty list. Of a report and a message, it gives what has their `n` only: flow refuses any other key
  of it, and its `points`.
- **`previous` is empty when no report led the run to its state**: before the first report, and when the maintainer
  sent the run there, until the task of the state reports. A guard of that state then reads an empty `previous`, as its
  prompt did.
- **Only a report that is `done` or `nothing_to_do` is in it**: flow handles the others itself.
- **An answer is no step of the run**: the report of a task that another one asked is in `last.<task>` and `all.<task>`,
  but it is neither `report` nor `previous`. See "A question to another task".
- **A rule reads the memory before the report that comes**, which is `report`: `last` and `all` do not have it yet. A
  guard reads it once the report is there.

## The report

Every task ends with the same report, whatever the workflow: one JSON object, an envelope and a list of points.

```json
{
  "task": "check",
  "outcome": "done",
  "head": "3e03c9e42718473aa607252aab95aa4533f4c428",
  "summary": "Two findings: the second paragraph says the contrary of the title.",
  "points": [
    {"kind": "finding", "text": "The second paragraph says the contrary of the title.",
     "detail": "The title says that the cache loses nothing, the paragraph that a write is lost at a restart."},
    {"kind": "finding", "id": "F1", "text": "The last sentence has no verb."}
  ]
}
```

The envelope, where every key is required:

| Key | What it is |
| --- | --- |
| `task` | the name of the task |
| `outcome` | how it ended, below |
| `head` | the full hash of the worktree's `HEAD` when the report is written |
| `summary` | what was done or found, in plain sentences |
| `points` | the list of points, `[]` when there is none |

The outcomes. The memory has the first two only: flow handles the others itself, in every workflow.

| `outcome` | When | What flow does |
| --- | --- | --- |
| `done` | the task is done | takes a line of `next` |
| `nothing_to_do` | what the task asks was already so, and nothing changed | takes a line of `next` |
| `needs_decision` | the agent cannot go on without the maintainer | asks its `question` points, gives the answer to the same agent, and waits for its next report |
| `needs_answer` | the agent asks another task of its workflow | starts that task with its `question` points, gives its report to the same agent, and waits for its next report: see "A question to another task" |
| `failed` | the task cannot be done, `summary` says why | pauses the run: see "An agent that stops" |

A point has `kind`, and the keys of its kind: see "The kinds of points". In a report `done` or `nothing_to_do`, a point
that leaves out its key of the form `id` is new, and flow gives it its id, as `F2` for the first one above, in a run
where the greatest id of a finding is `F1`.

A report comes only from the conversation that has the run: the one of the task under way, which is the task of the
state, or the task that its agent asked, until its answer. flow writes the name of each conversation in the settings of
its agent, as it writes its run, and the model never writes it. A report from another one is refused, saying that the run is not at its task: its agent ends its
turn and sends no other, as under another task its report would be taken for that one. Nothing is kept of it.

What flow refuses, beyond a wrong form:

- an unknown key of the envelope;
- a kind, a key or a value of a point that the workflow does not declare, a key that is not of its form, and a required
  key left out;
- a `task` that is not the one sent;
- a `question` in a report that is neither `needs_decision` nor `needs_answer`, and one of these with no `question`;
- a `to` in a report `needs_decision`, and a report `needs_answer` whose questions do not all have the same `to`;
- a `needs_answer` to a task that the task of the report may not ask, or has asked as many times as its `asks` says in
  this turn;
- a `head` that is not the worktree's `HEAD`. A `null` is refused too: two of them would be equal, and a guard that
  compares two `head` would see no change;
- an `id` that is not that of a point of its kind in the memory, in a report `done` or `nothing_to_do`: the refusal says
  to leave it out for a new point;
- in such a report, a value of a `ref <kind>` or a `refs <kind>` that names no point of that kind in the memory before
  it, as `point 3, a response: "answers" names no finding "F01", as their ids are F1, F2`;
- a point that breaks a rule of its kind.

It does not check that a task answers each point that it was sent. A workflow that wants it has a kind of point for the
answer, and a `let` for what is left.

A wrong form gives its first problem only, as serde does: an envelope with a key left out, a point with no `kind`, or
a key that is neither a text nor a list of texts. The rest is given all at once, each point by its place, from 1.

The report that flow takes is kept with the ids that it gave, and the rules of the kinds read it with them. The answer
of `task_report` says them after its sentence, each with the place of its point, as
`flow gave the ids: F8 (point 2), F9 (point 3).`, and says nothing of ids when flow gave none. flow gives and checks
the ids only in a report that a guard reads, `done` or `nothing_to_do`, as the rules of the kinds: a report that asks
or fails is kept as the agent gave it, so that an agent can always ask.

### The kinds of points

The kinds of points are the workflow's, in `[points]`: each has `about`, what it is, and `keys`, each with its form and
what it means. The agent reads them in its system prompt, after the files of its own, and the tool `task_report` is the
same for every workflow.

```toml
[points.finding]
about = "Something to fix."
keys.id       = "id: Its name, kept when the same one is found again."
keys.severity = "high | low: How much it weighs."
keys.detail   = "text?: What shows it, and how to fix it."

[points.response]
about = "What was done for a finding."
keys.answers  = "ref finding: The finding that it answers."
keys.also     = "refs finding?: The other findings that it answers."
```

- **A form is `text`, `id`, `texts`**, a list of texts, **`ref <kind>`, `refs <kind>`, or the values that the key
  takes**, two or more, as `high | low`. Then `:`, and what the key means, for the agent.
- **An `id` is the name of a point**, which a guard names it by. A kind has one key of the form `id` at most, which flow
  refuses with a `?`: it can always be left out. **flow gives it to a new point**, which leaves it out, in a report
  `done` or `nothing_to_do`: the prefix of its kind, then 1 and the greatest number of the ids of that form of its kind
  in the memory, the reports `done` or `nothing_to_do` of the run. A report that asks or fails keeps the ids that its
  agent wrote, unchecked, so they count for nothing: flow gives none in it. With no number left, the point is refused.
  Given by the agent in such a report, it is that of a point of its kind in the memory, the same one found again, else
  the report is refused. No other point of its kind has it in the report, as a rule checks it: in a report that a guard
  reads. A problem of the point names it by the id that the agent wrote, as `point 2, a finding "F1"`, and a new point
  by its place alone, as `point 1, a finding`: the id that flow gives it for the check is not one that the agent could
  write back.
- **The prefix of a kind with a key `id`** is the shortest head of its name, in capitals, that no other kind with a key
  `id` has of the same length, as flow reads the workflow: `F` for `finding` alone, `FI` and `FA` for `finding` and
  `family`. A name shorter than that length is taken whole: `FIX` and `FIXE` for `fix` and `fixed`.
- **`ref <kind>` names a point of that kind** by its `id`, a text, and **`refs <kind>` names several**, a list of
  their ids, `[]` when there is none. flow refuses at reading a kind that does not exist or has no key of the form
  `id`, as `question`; a key can name a point of its own kind. In a report `done` or `nothing_to_do`, each value is
  the id of a point of that kind in the memory before the report: not a new point of the same report, whose id exists
  only by it. Else the report is refused, with the ids that exist. A guard and a rule read a `ref` as a text, and a
  `refs` as a list.
- **A form that ends with `?` can be left out**: a guard reads it with `has`. The others are required.
- **`question` is flow's own**: it asks the maintainer with it, or another task. Its keys are `text`; `options`, a list
  of texts, the recommended first; `detail`, which can be left out; and `to`, the task that answers, in a report
  `needs_answer` only. A workflow does not declare it.
- **`blocker` and `reply` are flow's own too**, in a workflow that has a forge task: it declares neither. With no forge
  task, they are not its kinds, as they would change the prefixes of its ids. A `blocker` is what keeps a pull request
  from its merge, in a report of a forge task only: `id`; `on`, `branch | check | thread | review`; `name`, the base for
  `branch`, the check, the id of the thread, or the id of the review; `text`; and `detail?`, the message of git for a
  branch that could not be brought onto its base nor published, or what the forge says of a conflict, the end of the log
  of a red job, 100 lines at most, the link of a check with no log, the comments of a thread, or the body of a review.
  The name of a check is unique in a look: its name, with its workflow where the forge has one, and its id when two
  still share it. A `reply` answers a blocker, and any agent writes it: `to`, `ref blocker`, and `text`, which flow
  posts in the thread of that blocker, then resolves it where the forge can. flow refuses, as a rule of its own, a
  `reply` whose blocker is neither `on = thread` nor `on = review`.
- **A review that flow answered is no blocker**, as a thread whose last comment has a marker of flow: once flow has
  posted a `reply` to it after it was given. flow knows it from the journal, by the `to` of the reply and the id of the
  review that its blocker names, and from the marker `<!-- flow <n>.<place> -->` of its comment on the pull request. A
  new review of the same reviewer that asks for changes again is a new blocker. So an agent that answers a review with
  no fix does not send the run round.
- **A workflow declares which key names which kind**, and flow checks only that the name exists. It never decides
  that two points are the same thing, such as a finding found again: that takes a model, so a task. The rules of a
  kind hold what the guards count on.
- **A blocker keeps its id** when the last report of its task has one of the same `on` and `name`. That it is the same
  one is a fact of the forge, not the choice of a model: flow still decides no sameness that takes a model, and the
  memory still comes from the journal alone, as decision 3 says.

### The rules of a point

What a workflow wants of a point beyond its form is in the rules of its kind, under `check`: each one is a CEL expression
that a point of the kind must hold, and its key is what tells a point that does not. flow refuses a report with each
point that breaks a rule, after its own problems, in the order of the points, then of the rules, and the agent mends it.

```toml
[points.finding.check]
"a `high` says what shows it, in `detail`" = "point.severity != 'high' || has(point.detail)"
```

The agent reads `point 1, a finding "F1": a \`high\` says what shows it, in \`detail\``, for a finding that it gave
the id `F1`, and `point 1, a finding: ...` for a new one, whose id it left out.

- **A rule reads `point`**, each point of its kind in turn, and the memory before the report that comes: `report` is
  that report, and `last` and `all` what was there before it. A `let` reads the same, but not `point`.
- **They check a report that a guard reads**, `done` or `nothing_to_do`: one that asks or fails reaches the maintainer
  as it is, so that an agent can always ask.
- **A rule must give true or false**: flow refuses, when it reads the workflow, one that gives a text, a list or a
  point, and one that reads a key that does not exist.
- **A rule that has no value pauses the run**, such as one that reads a key left out with no `has`, and the report is
  not kept: no guard acts on a report that the workflow has not checked. The agent is told to end its turn, not to mend
  its report. The workflow is wrong, not the report: the maintainer mends it, starts flow again for it to read it, then
  restarts the task, as the pause says. When flow or another rule refuses the report all the same, the agent mends it
  first, and the rule is told once nothing else is wrong.
- **A workflow with no rule takes any point of the form of its kind.**

## The prompts

```text
Write this on the branch {{run.branch}}, in {{run.worktree}}: {{run.brief}}

What the last check found: {{last.check.points('finding')}}

What the maintainer said: {{all.maintainer}}
```

- Between `{{` and `}}` is a CEL expression, with the same names and `let` as the guards. A new value is a new `let`, with no Rust.
- `run` holds what only flow knows: `repo` (the repository, as "The run" writes it), `subject` (the short name of the
  run), `brief` (what the maintainer asks), `worktree`, `branch`, `head`, `scratch` (a new folder), `language` (the
  maintainer's), `stateless` and `earlier`. Only a prompt reads it, between its own `{{` and `}}`: flow refuses it in a
  guard and in a `let`.
- **`run.earlier` names the earlier runs of the same repository and subject**, oldest first, the cleaned ones too, as
  `task_journal` and `runs_journal` take them: a run of the list by its name, a cleaned one by its folder in
  `cleaned/`. It is `[]` for the first run of a subject. flow finds them when it puts the run in the queue, and keeps
  them with it. The engine only gives the names: what an agent reads there is the prompt's to say, such as
  `Earlier runs, to read with task_journal: {{ size(run.earlier) > 0 ? run.earlier : 'none' }}.`
- **`run.stateless` is true when the task starts in a new conversation**, which knows nothing of the run: its agent is
  `stateless`, or flow has no id of the conversation that it kept. Else the task goes to a conversation that has done
  the earlier ones, and its prompt need not give them again: so it is for an agent whose process ended, and which a new
  process takes on in its conversation. A new one gets the last report of its task, such as
  `{{ run.stateless ? last.write : [] }}`, and reads the rest of the journal with `task_journal`: a prompt says so.
- **A prompt gives one report of a task at most**, the last one, such as `last.write`, and the points that are still
  open: those of the last reports, or of the reports since one that the loop comes back to, such as
  `all.check.since(last.write).points('finding')`. The journal grows with the run, and a prompt has 120 KiB at most, as
  "The agents" says, so a prompt that gives each report would stop a long run, and one that gives the points of every
  report grows with the run as it does. The rest of the journal the agent reads with `task_journal`, which its prompt
  names, and the points of the whole run with its `points`, one kind or more in one call. The simulation fails a prompt
  that gives two reports of the same task, such as `all.write`, `{{all}}` or `all.write.map(r, r.summary)` once the task
  has reported twice: see "The cases". It counts reports, not points: a point carries no marker, and a window such as
  `since(last.write)` lawfully gives points of several reports of one task, so the workflow keeps them to what is open.
  `previous` and `last.write` are one report only while `write` has answered no question since its step; after an answer
  they are two, and the simulation fails the prompt.
- A text goes in as it is, anything else as JSON. A value is never read again for `{{`: the text of a finding cannot fill
  a value.
- An expression ends at the first `}}`. flow checks it when it reads the prompt, as it does a guard.
- `report` is not in a prompt, nor in a `let` that it uses, as the report of the task has not come: flow refuses it
  there. `previous` is the one that led the run to the state, empty when none did: before the first report, as in the
  prompt of the first task, and when the maintainer sent the run there.
- When the maintainer sent the run to the state, flow says it after the prompt, with their words: see "A run sent to a
  state".
- When another task asks the task, flow says after its prompt which one asks, and the questions: see "A question to
  another task".
- After the prompt of a task that has `asks`, and after the words of the maintainer, flow says each task that its agent
  may ask, with its `about` and how many times are left in this turn: the prompt need not say it.

## The agents

flow reaches an agent only through the trait `Runner`: start it, send it a message, tell whether it runs, whether it is at
rest and when it ends, stop it. It makes the worktrees too. `Orca` is its one runner, which runs each agent in a
terminal, in the worktree of its run, through the program `orca`. Each choice here was tried in Orca 1.4.310:

- **The terminal ends with its agent**, as flow runs `exec claude`. `orca agent launch` starts an agent with less work,
  but leaves a shell when the agent ends, and still says that it runs: the next message would be run as a command.
- **The title of a terminal is `<repo> <subject> <task> (<conversation>)`**, such as `4thlabs/flow #12 write (3-write)`,
  on any forge, and ends with the name of its conversation: by it, with `orca terminal list`, flow finds the agent that
  a cut start left, among the terminals whose process runs. The title given when the terminal is made stays when the
  agent sets its own. A tab that the maintainer renamed is not found.
- **A repository is found among the projects of Orca by its id**, in `is_of`, the same for any forge:
  `github.com/<owner>/<name>` matches the id `github:<owner>/<name>`, `<host>/<path>` the id `git:<host>/<path>`, and
  a path with no host the one project whose id ends with it. When two projects have it, as a repository on GitHub and
  on a Forgejo, flow refuses it, and says to write its host first. It drops the `_git/` of the id of Azure DevOps: still
  to try in Orca.
- **An agent is known by its process**, the `incarnationId` of Orca. When an agent crashed, Orca may open a shell at its
  place, with the same tab and the same `ptyId`: flow sees that its agent has ended, and types nothing there. A handle
  that Orca no longer knows is looked for again by this process. When the machine of Orca restarts, the agents
  end: flow then pauses their runs.
- **The first prompt is a file**, given to the agent as it starts, so no shell changes the text. It has 120 KiB at most: a longer
  one pauses the run.
- **An agent has started once it has taken its first prompt.** Orca takes a message sent before, and the agent never
  gets it. Orca lists a Claude as `done` from its SessionStart, with no last message, before it takes its prompt: flow
  waits until it is `working`, or `done` with a last message. `--wait-submit` of `orca terminal send` saw no turn
  start, neither of an agent at work nor of one at rest: flow does not use it. Tried in Orca 1.4.328.
- **A message is typed** with `orca terminal send`. An agent at work reads it without stopping. The mail of Orca needs a
  terminal that sends it, and flow has none.
- **Orca tells when an agent ends**, with `orca terminal wait --for exit`, a crash too: flow does not ask again and again.
  Only at the start of an agent does it look, 4 times a second, until it has taken its prompt: Orca has nothing sure
  that tells it.
- **Claude tells when an agent ends a turn**, with its hooks `Stop` and `StopFailure`, which flow adds with `--settings`
  to those of the maintainer. When flow is not there, the agent goes on as if nothing were, and that end of turn is lost:
  flow makes up for it at its next start, see "An agent that stops".
- **Orca tells an agent at rest from one at work**, in `orca agent list`: its state is `done` once its turn is over, and
  `working` before, or while a command that it started in the background still runs. Tried in Orca 1.4.311.
- **A conversation that Claude does not have ends `claude --resume` at once**: the agent did not start, and flow begins
  a new conversation. Tried in Orca 1.4.326.
- **An agent has no other MCP server than flow**, with `--strict-mcp-config`: one that the maintainer added could hold the
  tools that answer an agent.
- **An agent asks for no permission**: flow starts it with `--permission-mode bypassPermissions`, as nobody is at its
  terminal to allow a command. So it can run anything that the user of flow can. It has no dialog and no plan mode
  either, which would wait for somebody: it asks by its report.
- **The maintainer opens each repository once in Claude Code**, to trust it: its worktrees are then trusted too. Else the
  agent does not start, and flow says what its terminal asks.

## The forge

flow reaches a forge only through the trait `Forge`, in `src/core/src/forge.rs`, as it reaches the agents through
`Runner`, and git through `SourceControl`. `Forge` holds only the calls to the API of a forge, and no git. Its three
implementations are `forge/github.rs`, `forge/forgejo.rs` and `forge/azure.rs`, for GitHub, Forgejo and Azure DevOps, as
`runner/orca.rs` is the one of `Runner`. A forge is `Clone + Send + Sync + 'static`, and its functions are native async.
Only an implementation knows its forge: the engine, the contract, the workflows, the prompts and the UI name none. A
workflow has flow do the work of its pull request in a forge task, a task with no agent: see "The forge task".

- **`repo(remote)` gives `Repo { host, path }`**, from the URL of the remote `origin` of the worktree. `path` is what
  the API of the forge names: `owner/name` on GitHub and Forgejo, `organization/project/name` on Azure DevOps, whose
  remote holds `_git/`, or `ssh.dev.azure.com:v3/` over SSH. Only the implementation knows the shape.
- **`publish(repo, branch, base, title, description)` gives `PullRequest { number, url }`**: it finds the open pull
  request of the branch and updates its title and its description, or opens one.
- **`look(repo, pull request)` gives a `Look`**: `state`, open, merged or closed; `head`, the commit that the forge
  sees; `strict`, whether the forge wants the branch up to date with its base before the merge; `checks`, each with its
  name, pending, passed or failed, whether it is required, its link, and its job when the forge runs it itself, with
  each required check of the base, pending while it has not reported on the head; `conflict`, true when the forge says
  that the pull request has one: `mergeable` `CONFLICTING` on GitHub; `mergeable` false on Forgejo, for a pull request
  that is not `draft`, at two looks in a row on the same head, as it is false too while Forgejo computes it, after an
  error, and for a work in progress; `mergeStatus` `conflicts` on Azure DevOps; `threads`, each with its id, whether it
  is resolved, and its comments, each with its author and its body; `reviews`, those that ask for changes, given on the
  head, each with its id and its body; `pending`, the reviews asked of a bot and not given on the head, and, for 30
  minutes after the push, each bot that reviewed an older head of the pull request and not this one, so that a bot that
  reviews each push unasked is waited for; and `merge`, what the forge still asks before the merge, in its own terms,
  such as an approval, a review that still asks for changes after a fix or an answer, or a branch behind on a forge that
  is `strict`. A `conflict` is a blocker `on = branch`, named by the base, with what the forge says in `detail`: the
  next forge task calls `publish`, which rebases, and git tells the agent the conflict. A look whose `head` is not the
  worktree's `HEAD`, which `publish` of `SourceControl` gave, counts as pending at one look: the forge has not seen the
  push yet. A new head counts as pending too until a check reports on it, or 5 minutes after the push when none does: so
  a repository with no CI still goes on, and a run does not turn `ready` before its CI has started. The comments on the
  pull request itself are left out, as most are the notices of bots, except those that carry a marker of flow: so flow
  sees its answer to a review, and does not post it twice.
- **`log_tail(repo, job, lines)` gives the end of the log of a job that the forge runs.** A status of an outside CI has
  only its link.
- **`answer(repo, pull request, to, text)` posts the text in the thread `to`, and resolves it** where the forge can.
  `to` is typed, `Target::Thread(id)` or `Target::Review(id)`. Where the forge cannot resolve, it only posts: the engine
  never knows which. To a review, it posts a comment on the pull request: flow dismisses no review: once a fix pushes a
  new head, the review is of an older commit, and once flow has answered it, it is no blocker either.

**The branch is not the forge's: it is the trait `SourceControl`'s**, in `src/core/src/source_control.rs`, beside
`Runner` and `Forge`, with git as its one implementation, `source_control/git.rs`. The engine names git no more than it
names a forge. It holds what the forge task needs, in the words of the engine:

- **`remote(worktree)` gives the URL of the remote**, which `Forge::repo` reads.
- **`base(worktree)` gives the default branch of the remote**, the one that flow makes a worktree from, read at each
  start of the task. git reads it with `git ls-remote --symref origin HEAD`, not from the `origin/HEAD` of the clone,
  which a fetch does not update. flow gives it to both `publish`, and reads its protection and its required checks. A
  remote that names none, and a forge task whose branch is the base, as in a worktree of the user's on it, pause the
  run, with why.
- **`publish(worktree, branch, base)` brings the branch onto its base and publishes it**, and gives `Done { head }`,
  `Refused { message }`, with a message for the agent, or `Unreachable`, to try again later. git does it with three
  commands, whatever happened before, so after a restart of flow or a push refused they simply run again:

```sh
git fetch
git rebase origin/<base>
git push --force-with-lease --force-if-includes origin <branch>
```

If git refuses, flow aborts and gives the message of git to the agent, which deals with it: `Refused` is a blocker
`on = branch`, reported at once. A conflict, a change in no commit, a hook or a protected branch is such a refusal. A
commit of someone else on the branch stays on the remote, as `--force-if-includes` refuses the push: the agent takes it.
flow aborts only the rebase that it began itself, never one that an agent left under way: git then refuses, and its
message goes to the agent. A `git fetch` or a push that fails because the network or the forge does not answer is
`Unreachable`: it is tried again later, as a call to the API is, and goes to no agent. git pushes with the credentials
that it has already, the user's helper or SSH key, as an agent pushes: flow gives git no token. `publish` runs once at a
time for each repository, as its worktrees share `refs/remotes/origin/*`, and two fetches at once fail on the lock of a
ref. A failure of git on the lock of a ref, `cannot lock ref`, as the agents of other runs share those refs too, is
`Unreachable`, and tried again at the next look.

When `run.json` knows a pull request, the forge task looks at it first: merged, the task reports no blocker; closed,
the run stops. So it is at each start of the task: after a restart of flow, a push refused, or a `publish` or an
`answer` that failed. Once the run leaves its forge state after a merge, `run.json` forgets the pull request: a later
forge task opens a new one. A refusal before any pull request exists is reported before `Forge::publish`: the summary
then says that no pull request is open yet, in place of its link.

- **The forge of a repository is the host of its remote**, as its URL has it, `https://host[:port]/path`,
  `ssh://git@host[:port]/path` or `git@host:path`, with no `user@` of an HTTPS remote, no port and no `.git`.
  `github.com` is GitHub, and `dev.azure.com` is Azure DevOps, with the `ssh.dev.azure.com` of its SSH remotes, which
  takes the settings of `dev.azure.com`. Any other host needs
  `[forges."<host>"]` in the settings, with `kind`, `github`, `forgejo` or `azure`, and `api` when its API is not at
  the usual place of that kind, as on a server of GitHub Enterprise. An SSH alias of `~/.ssh/config` is a host of its
  own, which takes `kind` and `api` so. One flow runs the repositories of several forges, such as GitHub and a Forgejo
  of the user's own: see the settings in "The tools".
- **Each host names its token with `token_env`**, the variable of the environment that holds it, never the token: the
  settings hold no secret, as they hold only the hash of flow's own token. flow reads it when a forge task starts. An
  unknown host, or a variable that the environment lacks, pauses the run then, with a reason that names the host. A run
  with no forge task never reads them.
- **The token stays out of the journal, the logs and the prompts.** The client sends it in a header marked sensitive,
  which no log shows. An error of the forge says its status and its message, never the request, and no value of `run`
  holds the token. It is against a mistake only: an agent can run any command, and could read the environment of the
  user, as decision 11 says of flow's token.
- **Each client is a quoll contract with `#[server(none)]`**, with only the routes that flow needs: flow reaches each
  forge by its HTTP API, and runs no program of it, such as `gh` or `az`.

A call to a forge fails in four ways:

| Error | When | What the run does |
| --- | --- | --- |
| `Limited { until }` | a 429, or a 403 with `x-ratelimit-remaining: 0` or a `Retry-After`, or a 200 of GraphQL whose error is its rate limit | waits for its `Retry-After` when there is one, else until `x-ratelimit-reset`, `X-RateLimit-Reset` on Azure DevOps, with no pause |
| `Refused` | any other 401 or 403 | pauses, with a reason that names the token of its host |
| `Unreachable` | no answer, or a 5xx after the retries of quoll | tries again at each look; an hour after the first call that failed in a row, with no answer from the host since, pauses, with a reason that names the host and its `api` |
| `Other` | any other failure | pauses, with the message of the forge |

A thing that is not found is an answer where it may be absent, as a pull request not opened yet, and else `Other`. A 403
on a read of the protection or the rules of a branch is the forge saying nothing: every check is reported, `strict` is
false, and the run does not pause. A `publish` or an `answer` that fails with no pause is tried again from the top of
the forge task, whose steps can each be done twice. An `answer` whose target the forge does not find, or that it
refuses, other than for its token or its rate limit, is told once to the user and counts as posted: it does not pause
the run, and `run.json` keeps it, so a restart does not post it again.

The tests of the engine have a made-up forge, in `src/core/tests/fixtures/`, as they have a made-up runner. `flow test`
and the simulation call no forge: they draw the reports of a forge task, as they draw those of an agent.

### The three forges

What flow calls on each forge, from the docs of GitHub's REST and GraphQL APIs, the API description of Forgejo 16, and
the REST API 7.1 of Azure DevOps. `R` is `/repos/{owner}/{repo}` under `https://api.github.com`, or
`https://<host>/api/v3` on GitHub Enterprise Server, with GraphQL at `https://api.github.com/graphql`, or
`https://<host>/api/graphql`, which flow derives from `api`; `/repos/{owner}/{repo}` under
`https://<host>/api/v1` on Forgejo; and `git/repositories/{repo}` under
`https://dev.azure.com/{organization}/{project}/_apis` on Azure DevOps, whose `{repo}` is the id that
`GET git/repositories/{name}` gives.

| What flow needs | GitHub | Forgejo | Azure DevOps |
| --- | --- | --- | --- |
| push | `SourceControl`: git, to `github.com/{owner}/{repo}` | git, to `<host>/{owner}/{repo}` | git, to `dev.azure.com/{organization}/{project}/_git/{repo}`, or `ssh.dev.azure.com:v3/{organization}/{project}/{repo}` |
| the open pull request of the branch | `GET R/pulls?head={owner}:{branch}&state=open` | `GET R/pulls?head={branch}&state=open` | `GET R/pullrequests?searchCriteria.sourceRefName=refs/heads/{branch}&searchCriteria.status=active` |
| open it | `POST R/pulls`: `head`, `base`, `title`, `body` | `POST R/pulls`: `head`, `base`, `title`, `body` | `POST R/pullrequests`: `sourceRefName`, `targetRefName`, `title`, `description` |
| update its title and description | `PATCH R/pulls/{number}`: `title`, `body` | `PATCH R/pulls/{index}`: `title`, `body` | `PATCH R/pullrequests/{id}`: `title`, `description` |
| its state and head | GraphQL `PullRequest`: `state`, `OPEN`, `MERGED` or `CLOSED`, and `headRefOid` | `GET R/pulls/{index}`: `state`, `merged`, `head.sha` | `GET R/pullrequests/{id}`: `status`, `active`, `completed` or `abandoned`, and `lastMergeSourceCommit` |
| its conflicts | `mergeable`, `CONFLICTING` or `UNKNOWN` while GitHub computes it | `mergeable` | `mergeStatus`, `conflicts` |
| behind, and `strict` | GraphQL `mergeStateStatus` `BEHIND`; `baseRef.branchProtectionRule.requiresStrictStatusChecks`, and the rules of its rulesets, `Ref.rules` or `GET R/rules/branches/{base}` | `merge_base` of the pull request, not `base.sha`; `block_on_outdated_branch` of `GET R/branch_protections` | no policy asks for it: `strict` is false |
| its checks, on the head | GraphQL `Commit.statusCheckRollup.contexts`: `CheckRun` (`name`, `status`, `conclusion`, `detailsUrl`, `databaseId`) and `StatusContext` (`context`, `state`, `targetUrl`) | `GET R/commits/{sha}/status`: `statuses` (`context`, `status`, `target_url`); the jobs: `GET R/actions/runs?head_sha={sha}`, then `GET R/actions/runs/{run_id}/jobs` | `GET policy/evaluations?artifactId=vstfs:///CodeReview/CodeReviewId/{projectId}/{id}`, `7.1-preview.1`: `status`, `context`; `GET R/pullRequests/{id}/statuses`: `state`, `context.name`, `targetUrl` |
| the end of the log of a red job | `GET R/actions/jobs/{job_id}/logs`: a 302 to another origin, valid a minute | `GET R/actions/jobs/{job_id}/logs`: `text/plain` | `GET build/builds/{buildId}/timeline`: the record `failed` and its `log.id`; `GET build/builds/{buildId}/logs`: `lineCount`; then `GET build/builds/{buildId}/logs/{logId}?startLine=&endLine=` |
| which checks are required | GraphQL `baseRef.branchProtectionRule.requiredStatusCheckContexts`, and the rules of its rulesets; `isRequired(pullRequestNumber:)` of `CheckRun` and of `StatusContext` | `enable_status_check` and `status_check_contexts`, patterns, of `GET R/branch_protections` | `configuration.isBlocking` of each policy evaluation |
| the threads, and whether each is resolved | GraphQL `PullRequest.reviewThreads`: `id`, `isResolved`, `comments` (`author`, `body`) | no thread: `GET R/pulls/{index}/reviews`, then `GET R/pulls/{index}/reviews/{id}/comments`: `path`, `position`, `resolver`, `user`, `body` | `GET R/pullRequests/{id}/threads`: `id`, `status`, open while `active` or `pending`, `comments` (`author`, `content`, `commentType`) |
| an answer in a thread | GraphQL `addPullRequestReviewThreadReply`: `pullRequestReviewThreadId`, `body` | `POST R/pulls/{index}/reviews/{id}/comments`, in the review of its first comment: `path`, `new_position`, `body` | `POST R/pullRequests/{id}/threads/{threadId}/comments`: `content`, `parentCommentId` |
| resolve a thread | GraphQL `resolveReviewThread`: `threadId` | none | `PATCH R/pullRequests/{id}/threads/{threadId}`: `status` `fixed` |
| a review that asks for changes | GraphQL `PullRequest.reviews`: `state` `CHANGES_REQUESTED`, `commit`, `body`, and flow's own comments, marked, `PullRequest.comments` (`body`), in the same query; a comment on the pull request: `POST R/issues/{number}/comments` | `GET R/pulls/{index}/reviews`: `state` `REQUEST_CHANGES`, `commit_id`, `body`, `stale`; a comment: `POST R/issues/{index}/comments`, and flow's own, marked: `GET R/issues/{index}/comments` | `GET R/pullRequests/{id}/reviewers`: `vote` -5, waiting for the author, or -10, rejected, with no commit; a comment: `POST R/pullRequests/{id}/threads`, with no `threadContext` and `status` `closed` |
| what the forge still asks before the merge | GraphQL `PullRequest.mergeStateStatus`, as `BLOCKED` or `BEHIND`, and `reviewDecision`, as `REVIEW_REQUIRED` or `CHANGES_REQUESTED` | `mergeable` of the pull request; `required_approvals` and `block_on_rejected_reviews` of `GET R/branch_protections`, against the reviews `official` | `mergeStatus` of the pull request; the policy evaluations whose `status` is not `approved` |
| the review of a bot, not given on the head | GraphQL `PullRequest.reviewRequests`, whose `requestedReviewer` may be a `Bot`; `GET R/pulls/{number}/reviews`: `user`, `commit_id` | `requested_reviewers` of the pull request; `GET R/pulls/{index}/reviews`: `user`, `commit_id`, `stale` | none |
| the token | `Authorization: Bearer <token>`, with `X-GitHub-Api-Version` and a `User-Agent` | `Authorization: token <token>` | `Authorization: Basic`, with an empty user and the token |
| pages | `Link`, `per_page` 100 at most; GraphQL `first` 100 at most, `pageInfo.endCursor` | `Link` and `X-Total-Count`, `page` and `limit` | `$top` and `$skip`; `continuationToken` for the builds |
| rate limit | `x-ratelimit-remaining` and `x-ratelimit-reset`, a 403 or a 429, `retry-after`; GraphQL in points, its error in a 200 | none in its docs | a 429 with `Retry-After`; a request delayed is a 200 with `Retry-After` and `X-RateLimit-Reset` |
| the longest title and description | none in its docs: 65536 characters is said of the body, to try | none in its API description | a description of 4000 characters; none for the title |

Where a forge lacks something:

- **Forgejo has no thread, and no route to resolve one.** A thread is the review comments of one `path`,
  `original_position` and `original_commit_id`, which stay when a push moves the line, and its id is the id of the first
  one. It is resolved when its `resolver` is set, by the user in the page. flow answers at that place, with a comment in
  the review of its first comment; else with a new review `COMMENT` of one comment, `POST R/pulls/{index}/reviews`. Both
  are review comments of that place, so of the thread. A thread whose last comment is the answer of flow, with its
  marker, is open no more.
- **Azure DevOps asks no bot for a review, and has no `strict`**: `pending` stays empty, and `strict` false. A build of
  a policy that expires when the base moves is pending again, and flow waits for it as for any check.
- **A status of an outside CI has no log**, on any forge: its blocker gives its link.
- **A title or a description longer than the forge takes is cut to it**, the description with a last line that says so.
- **A vote of Azure DevOps has no commit**: its blocker is named by its reviewer and the head that the look gives,
  so a vote of -5 or -10 after a new push is a new blocker. It is a blocker until the reviewer changes it, flow
  answers it, or a push resets it, where a policy of the branch says so.
- **GitHub gives the log of a job at another origin**, which quoll follows with no credential.

What quoll lacks for these routes, each with what flow does until it has it:

- **Pages by the `Link` header**, on GitHub and Forgejo ([quoll#23](https://github.com/4thlabs/quoll/issues/23)), and
  by a cursor in the body, in GraphQL ([quoll#80](https://github.com/4thlabs/quoll/issues/80)): flow loops by hand.
- **A pair of the query fixed for every route**, as `#[header]` fixes a header: Azure DevOps wants `api-version=7.1`,
  and `7.1-preview.1` for the policy evaluations. Until then, it is an argument of each route.

Every other route fits: each parameter fills a whole segment, the log of Forgejo is a `Text`, the one of GitHub `Bytes`
after the redirect, an error of GraphQL in a 200 an envelope, as the guides of quoll read Slack, and the token of
Forgejo a scheme of flow's own.

Still to try, as the docs leave it open:

- **Azure DevOps, all of it**, as flow has no account there: the name of a repository in place of its id, which only
  `GET git/repositories/{name}` says it takes; the two forms of `artifactId` that the docs give; the build of a policy,
  which a policy evaluation names only in its `context`; a thread that flow opens to answer a review created `closed`;
  the remotes of `<organization>.visualstudio.com` and of `https://<organization>@dev.azure.com`; the settings of
  `dev.azure.com` for `ssh.dev.azure.com`; a vote named by its reviewer and the last push; and the id that Orca gives
  its repositories.
- **GitHub**: the `databaseId` of a check run as the id of its job; the rules of a branch, and the review that a bot
  is asked for, read with a token that is not an admin's.
- **Forgejo**: what the page groups a conversation by; the value `REQUEST_CHANGES` of the `state` of a review, which its
  API description does not list; whether a comment may be added to a review already given, and whether the page shows an
  answer in the conversation of its thread; which protection is the one of the base, as `rule_name` is a pattern; which
  job of `actions/runs` is which status; who may read `branch_protections`; and whether the `merge_base` of a pull
  request moves when the base moves, and whether its differing from `base.sha` means that the branch is behind; and
  whether a `mergeable` false at two looks in a row on the same head, of a pull request that is not `draft`, is a
  conflict only.

### The forge task

A task with `forge`, the file of its text, in place of `prompt` and `agent`, is a forge task: flow does it, with no
agent.

```toml
[tasks]
publish = { forge = "prompts/publish.md" }

[state.Publish]
do   = "publish"
next = [
  { id = "P1", if = "size(report.points('blocker')) == 0", to = "End" },
  { id = "P2", to = "Write" },
]
```

- **Its text is filled as a prompt**, with the same names, `run` too, and no `report`. Its first line is the title of
  the pull request, and the rest its description. An empty title pauses the run.
- **It does, in order**: the look at a pull request that `run.json` knows, and `publish` of `SourceControl`, of "The
  forge"; `publish` of `Forge`; then it posts each `reply` of the reports `done` or `nothing_to_do` since its last
  report; then it looks, again and again, until it has something to report. When a look still has a head that is not
  the worktree's `HEAD` at the next round, someone pushed to the branch: flow calls `publish` of `SourceControl` again,
  git refuses, and the agent takes the commit. A forge slow to see a push for two looks has `publish` called once more
  too, which rebases and pushes when the base moved, so the CI runs once again.
- **It gets no notice of a send, nor the list of the tasks that it may ask**, as no agent reads them. A run sent to a
  forge state starts its task at once, with no place.
- **It reports its blockers once the required checks have ended** and no review asked of a bot is pending, and at once
  for a blocker `on = branch`, from git or from the `conflict` of a look. A required check that is pending holds the
  report, with no limit; the wait for the review of a bot ends 30 minutes after the push. A required check that has not
  reported an hour after the push is told to the user once, with its name, and the run keeps waiting. Once the run is
  `ready`, it reports any blocker at once: a check turned red, a `conflict`, a new thread, a new review that asks for
  changes. A report with no blocker comes at the merge only. A pull request closed with no merge stops the run, as
  `runs_stop` does, and the user is told why.
- **It reports the required checks only** when the forge says which, and every check otherwise, as when it says that
  none is: a red check that is not required would else send the run round for ever. With no required check named,
  every check on the head holds the report until it ends, as a required one does.
- **flow writes its report**, `from: "flow"` in the journal, `done`. Its `head` is the worktree's `HEAD`, which
  `publish` of `SourceControl` gave, and its summary the link of the pull request first, or that none is open yet, then
  what it found, in a sentence. It goes through the same code as the report of an agent, which gives and checks the ids,
  and the memory has it as any report: `last.<task>`, `all.<task>`, `report` and `previous`. A report that flow's own
  checks refuse pauses the run, with why: it is a fault of flow, as no agent can mend it.
- **Each comment that flow posts ends with a marker**, `<!-- flow <n>.<place> -->`, the `n` of the report of its reply
  and the place of the reply in it, which the pages of GitHub and Forgejo do not show: on Azure DevOps, still to try. A
  thread whose last comment has a marker of flow is no blocker. flow does not post a reply whose marker is already in
  its thread, as after a restart. A marker counts only when its `<n>.<place>` names a `reply` of the journal whose
  blocker is that thread or that review: a copied one counts for nothing. The marker tells flow's comments, not their
  author, as the token may be the user's own.

### The wait for the merge

While its forge task is under way, a run has no agent and no place, and a run paused at its forge task takes none
either, as no agent is there. It has one of two statuses of its own:

| Status | What it means |
| --- | --- |
| `waiting` | its forge task waits for the checks, or for the review of a bot |
| `ready` | flow has nothing left to do: the merge is the user's, with what the forge still asks, in `merge` |

- **The user is told once that the run is `ready`**, with the link of its pull request and what the forge still asks
  before the merge, which the view of the run shows too. A message of the user is
  refused, as no agent is there. `runs_restart` with a state and `runs_stop` work as for any run.
- **When the task reports and the next task has an agent**, the run goes to the queue, at the place of its order, as
  a run sent to a state does.
- **flow looks every minute while `waiting`, and every 10 minutes while `ready`**.
- **A restart of flow keeps the wait**: `run.json` has the status, and the number and the link of the pull request.
  The forge task runs again from its top, as each of its steps can be done twice.

| What happens | What flow does |
| --- | --- |
| the base moves, with no conflict | on a forge that is `strict`, with the branch behind: only the oldest `ready` run of the repository whose `merge` asks nothing but to be up to date has `publish` of `SourceControl` called again, and is `waiting` again, while the others wait for it. On one that is not: nothing is pushed, except once by a forge slow to see a push, as "The forge task" says, and the forge says a conflict at each look |
| a check turns red, a conflict, a new thread, a new review that asks for changes | the task reports its blockers, and the guards send the run to who fixes |
| someone pushes commits to the branch | git refuses the next push, and the task reports a blocker `on = branch`: the agent takes them |
| the user merges the pull request | the task reports no blocker, the guards take the run on, and once it has ended, it is cleaned on its own, with no force |
| the user closes it with no merge | the run stops, and says so |

A look costs one GraphQL query on GitHub; about 4 calls on Forgejo, the pull request, its status, its reviews and the
comments of the pull request, plus one for each review, with its protection once a round for each repository; and about
3 on Azure DevOps, the pull request, its threads and its policy evaluations. A log is read only for a red job. So 10
pull requests `ready` on GitHub take about 60 calls an hour, of the 5000 of a token.

- **flow asks the forge, at each look**, as it needs no address that the forge can reach: flow listens on this
  machine only.
- **Only the oldest `ready` run of a repository whose `merge` asks nothing but to be up to date is brought up to date**,
  as a run that still waits for an approval would hold the others, and as each merge makes the CI of the others run
  again: the forge still says their conflicts.
- **A merged run is cleaned on its own once it has ended**, not while a state after its forge task has work to do, as
  nothing is left to do then: a change in no commit keeps its worktree, as
  `runs_clean` does. A closed one waits for `runs_clean`.
- **A red check after a rebase counts as any step** in the rounds of a workflow, as flow cannot tell a red job that
  the base caused from one of the fix: when the rounds run out, the task that asks the user only asks.

## The run

A run takes one piece of work through a workflow, in a worktree for it alone. Who starts the run gives it two texts,
and a third one if they want:

- **its subject, a short name**: one line of 40 characters at most, such as `#12` or `fix-login`. The name of the run,
  of its folder and of its branch come from it, such as `flow-12`, and the news show it. A longer one is refused: what to
  do is in the brief.
- **its brief, what to do**, as long as needed: an issue to read, words of the maintainer, or both. It is not empty. It
  is what the run was started with, and stays so: a prompt reads it, and a guard does not, as the maintainer's words
  during the run are in the journal.
- **its title, what the lists call it**, such as the title of its issue: one line of 100 characters at most, not blank.
  It is left out when there is none, and the lists then show the subject. Who starts the run gives it: flow asks no
  forge for it. `run.json` keeps it, and a run written before titles has none, and still opens. No prompt and no guard
  reads it.

Its repository is a path, `owner/name`, or `organization/project/name` on Azure DevOps, which names the one project of
Orca that has it. When two forges have it, its host comes first, as `github.com/owner/name` or
`forge.example.com/owner/name`: see "The agents". Each run keeps, from its start, the id of the project of Orca that it
names, and `run.earlier` compares runs by it, so it finds those written with their host or without it: a run kept with
none is compared by its text. The name of the run takes its last segment, as `flow-12` for the subject `#12` of
`owner/flow`. The tickets come from elsewhere, not from the forge, and may be of another product, as Jira with Azure
DevOps: a text of the workflow in the description, such as `Closes #12` or `PROJ-12`, links the pull request to its
ticket, and flow passes it as it is.

It has a folder of its own:

| In the folder | What it is |
| --- | --- |
| `journal.jsonl` | the journal |
| `run.json` | what flow needs to go on after a stop: the state, its agents, the last report that it acted on, since when the run is in its status, the id of the project of Orca of its repository, and, for its forge task, the number and the link of its pull request, and the replies that it could not post |
| `prompts/`, `systems/` | what each agent was given |
| `scratch/` | a folder for each task, for what its agent writes out of the worktree |

- **A run tells since when it is in its status**, which `run.json` keeps: the journal cannot tell it, as a run that
  leaves the queue writes no entry there. While the run works, it is since it began the task of its state: it starts
  again when its status changes, and when the run enters a state, but not when a task that an agent asked starts, nor
  when its answer comes back. A run kept by an older flow has the moment of the last entry of its journal, or else the
  one when it was put in the queue.
- **Each conversation has an id**, which flow gives, and under which Claude keeps it on the disk. `run.json` keeps the id
  of each agent that keeps its conversation, after the end of its process too.
- **A report is kept, then acted on**, in two steps: the agent does not wait for what comes next.
- **A `stateless` agent is stopped when its task is done.** One that is not gets its next task as a message. When its
  process has ended, a new one goes on with its conversation, with `claude --resume` and the options of the first: what
  waits for the agent is its first message, its next task, an answer or the maintainer's words. No agent runs twice: the
  new process starts only once the last one has ended.
- **A conversation that cannot be resumed starts anew**, such as one whose file Claude no longer has: the runner says
  that the agent did not start, and flow starts a new conversation, with a new id, whose first prompt is the one of the
  task, filled with `run.stateless` true, then what waited for the agent. Once it has started, the journal says so, with
  an entry `why`, before the words or the report that follow, and `run.json` keeps the new id. Only then: when the runner
  cannot tell whether the agent started, the run is paused, as for any start, and when the new one does not start either,
  the next try goes on with the old conversation.
- **What fails between two tasks pauses the run**, as an agent that stops does: an agent that does not start, or cannot be
  stopped, a guard with no value. When the task was done, a restart goes on from its report, and does not do it again.
- **After a stop, flow opens the run again**: it acts on a report that it had no time to act on, then looks whether the
  agent is still there, and asks one at rest for its report. When flow stopped while it started an agent, for a task, an
  answer or the maintainer's words, the run is paused, as that agent may be there with flow not knowing it: it never
  starts a second one on its own. That pause is written in `run.json` alone while the start, or the answer to an agent that
  is still there, is under way: the list and the view of the run keep its status until it ends. So it is when the start fails: the run waits for a restart,
  and refuses words until then.
- **`run.json` keeps the start under way**, with the name of its conversation, until the runner says how it went. Before
  any new start, and before it stops the agents of the run, flow has the runner find the agent that a start cut by a
  stop of flow, or that gave no answer, left running, and stops it: it never takes it on. When the runner cannot say,
  nothing starts, and the run stays paused.

## The tools

`flow serve flow.toml` serves the runs, on this machine only: `listen` takes 127.0.0.1 or [::1]. `[ui]` gives a second
address, for a UI on another machine, which serves the routes of `Api` alone, behind the token. `flow window flow.toml`
serves them the same way, and shows them in a window, until it is closed: it is a flow too, and holds the runs.

**One flow at a time has the runs of a folder**: two would start the same agents. flow locks the file `flow.lock` of
that folder before anything else, before it listens, and holds it until it has closed its runs. A second flow on the
same runs stops there, with its reason, `another flow has the runs of <folder>: stop it first`, and changes no file of
theirs. `flow.lock` is a file, and flow takes only the folders that hold a `run.json` for runs.

```toml
listen    = "127.0.0.1:4170"
workflows = "workflows"  # a relative path starts from the folder of this file
runs      = "runs"
parallel  = 2            # how many runs work at once
language  = "French"
orca      = "orca"       # the program of Orca
page      = "web/dist"   # the page it serves, if any
token_hash = "…"         # the SHA-256 of flow's token, in hex, as `flow token` gives it
theme     = "theme.toml" # the colours of the window and of the page: left out, flow's
origins   = []           # the pages of other origins that may call the routes of the UI, such as "http://127.0.0.1:8790"

[ui]                     # a second address, for the UI alone: left out, flow opens none
listen = "0.0.0.0:4171"
hosts  = ["flow.example.com"]

[forges."github.com"]    # a forge that its host names: only its token. [forges] is only for a forge task
token_env = "GITHUB_TOKEN" # the variable of the environment that holds the token, never the token

[forges."forge.example.com"] # a host that says nothing of its forge
kind      = "forgejo"    # github, forgejo or azure
token_env = "FORGE_TOKEN"
```

Each tool is a route of the contract, in `src/api/src/api.rs`. There are two paths:

| Path | For | Tools |
| --- | --- | --- |
| `/agent/mcp` | the agents | `task_report`, `task_journal` |
| `/mcp` | the maintainer | `workflows_list`, `workflows_show`, `runs_join`, `runs_parallel`, `runs_set_parallel`, `runs_start`, `runs_list`, `runs_show`, `runs_journal`, `runs_say`, `runs_restart`, `runs_stop`, `runs_clean` |

The hooks of the agents come to `/hooks/turns/<conversation>`, as a new agent may have the name of the one before it. They are declared as routes too, in `src/api/src/hooks.rs`, and
are no tools: the agent does not see them.

The tools of the user are the routes of `Api`, which are served under `/api` too, for a UI:

| Route | Tool |
| --- | --- |
| `POST /api/join` | `runs_join` |
| `GET /api/runs`, `POST /api/runs` | `runs_list`, `runs_start` |
| `GET /api/runs/{run}` | `runs_show` |
| `GET /api/runs/{run}/journal?from&to&points` | `runs_journal` |
| `POST /api/runs/{run}/say`, `/restart?state`, `/stop`, `/clean` | `runs_say`, `runs_restart`, `runs_stop`, `runs_clean` |
| `GET /api/parallel`, `PUT /api/parallel?count` | `runs_parallel`, `runs_set_parallel` |
| `GET /api/events` | none: the changes of the runs, as server-sent events of `Change`, for a UI |
| `GET /api/theme` | none: the theme of the settings, for a UI, in the group `Look` |
| `GET /api/workflows`, `GET /api/workflows/{workflow}` | `workflows_list`, `workflows_show` |

The tools of the agents are the routes of `Agents`, which are served as tools only: an agent's request is no request of
a browser, and needs no route.

- **Each route of `Runs` takes flow's token**, over HTTP and over MCP, the stream too: `#[auth(Bearer)]` on the group.
  So does the route of `Look`, the theme, which is no tool.
  The session of the user sends it in a header of its MCP settings:

  ```bash
  claude mcp add --scope user --transport http flow http://127.0.0.1:4170/mcp --header "Authorization: Bearer <token>"
  ```

  The handshake and the list of the tools need none. The settings hold its SHA-256, `token_hash`, never the token,
  which `flow token` makes and prints with the line of the settings, and writes nowhere:

  ```text
  The token, which flow keeps nowhere: give it to your session and to the UI.
    <64 hex digits>
  The line of the settings, at their root:
    token_hash = "<64 hex digits>"
  ```

  The hash of the token given is compared in constant time, and the token is in no log, nor in an answer. A request
  with no `Bearer` token, as quoll reads it, gets a 401 that says how to send it, in the MCP settings: an
  `Authorization` of another scheme, such as `Basic`, is none. One with another token gets a 401 that says it is not
  the one of the settings. With no `token_hash`, flow starts, and each route of `Runs` answers a 401 that
  says how to make one, put its hash in the settings, and send it.
- **The token is needed on this machine too**: a page of any site, open in a browser of the machine, can send to
  127.0.0.1. So the routes under `/api` answer a `Host` of this machine only, against a site whose name was made to
  lead to it, and a page of their origin only: a `Sec-Fetch-Site` that is neither `same-origin` nor `none` is refused,
  and without it an `Origin` that is not the `Host`, `null` too. A request with neither header comes from no browser,
  and passes. A refusal is a 403. `/mcp`, `/agent/mcp` and the hooks refuse any `Origin`.
- **`origins` names the pages of other origins that the user trusts**, such as the page of a server of development:
  on `listen`, the routes under `/api` take a page whose `Origin` is one of them, whatever its `Sec-Fetch-Site`, and
  answer it with the headers of CORS, quoll's, its preflight too. It still needs the token. Each is an origin as a
  browser writes it, `http://127.0.0.1:8790`, checked by quoll, with no pattern of subdomains: flow compares it, with
  no case, with the `Origin` of the page. Left out, there is no CORS. The tools and the hooks still refuse every page,
  and the second address takes none of them.
- **The workflows take the token, and need none**: `#[auth(Bearer, optional)]`, as the page reads them with none. A
  wrong token is refused all the same.
- **`/api/events` says what changed, and carries no state**, for a UI: no tool. `{"kind": "run", "name": …}` once a
  run has written a change, a report, a state, a status, the user's words, a run put in the queue, ended or
  cleaned, and `{"kind": "parallel"}` once the number changed. The client reads again what changed: a run that it no
  longer finds has left the list. Each change is sent after it is written, and the stream subscribes before it
  answers: a client that reads everything once it is answered misses none. The stream ends when the client is late by
  more than the 256 changes that flow keeps, or when flow stops: the client follows it again, and reads everything
  again.
- **A run says since when it is in its status**, or, while it works, since it began the task of its state, in `since`, in
  RFC 3339 to the second, as the journal says its times.
- **A run says the task that its agent asked**, in `asked`, while that task is the one under way: once flow has acted
  on the report that asks, until a task reports its end, such as the answer, or the run is sent to a state. It is left
  out otherwise, and while no agent has the run, as when it is paused or over. It is the task that flow says is at
  work, from the reports that it acted on.
- **A server in process serves them with the token alone**: `flow_server::api` gives the router of `Api` with no guard
  of `Host`, for the window that holds flow and calls no port. `Flow::local` serves it in the process, behind a token
  that it makes at each start and gives the window alone: the hash of the settings is not that token's.
- **The routes of `Api` are on `listen`, and on a second address when `[ui]` asks**, as for a window on a flow of
  another machine. That address serves them and the page alone, and other machines may reach it. The MCP tools, the
  tools of the agents and the hooks are never served there: the agents and the hooks take no token, and `/mcp` is for
  the session of this machine. No route answers there without the token, the workflows too: a request under `/api`
  that carries no `Bearer` token, as quoll reads it, gets the 401 of flow, an `Authorization` of another scheme too,
  and quoll checks the value of one that it carries. That layer goes once the page of the UI takes the token. `[ui]` needs
  `token_hash`, and flow does not start without it. Its `listen` is any address but the `listen` of flow. Its `hosts`
  are the names of host that it answers to besides this machine, names alone, compared to the `Host` with no case and
  no port: left out, it answers this machine only, as through a tunnel to 127.0.0.1. On `listen`, a name of `hosts` is
  refused.
- **The second address goes behind a reverse proxy with TLS, or a tunnel**: else the token would go in clear. The proxy
  passes on the `Host` of the browser, as nginx does with `proxy_set_header Host $host`: `X-Forwarded-Host` is not read.
- **The page is served there too, but does not work**: it reads the workflows with no token, which that address
  refuses. It works on `listen` until the UI replaces it.

- **`runs_join` tells the session of the user how to use flow.** The instructions of `Api` at `/mcp` only name it,
  and say that its tools take the token. The agents get those of `Agents` at `/agent/mcp`, which name their two tools.
- **`workflows_list` reads the files at each call.** It gives, for a workflow that flow takes, its description and its
  numbers of states, of agents and of tasks asked, and a workflow that flow refuses too, with its problems.
  `workflows_show` gives one, with its states and their guards, its tasks with the tasks that each may ask, and its
  agents: what the page draws.
- **An agent does not see the tools of the maintainer**: it could answer its own question, and flow would take it for the
  maintainer. It is against a mistake only: the agents take no token, and an agent can run any command, so it could
  read the token in the MCP settings of the user's session: those of flow hold only its hash.
- **An agent gets its address as it starts**, with the name of its run in the header `X-Flow-Run`, of its tools and of its
  hooks, and the name of its conversation in `X-Flow-Conversation`, of its tools: its hooks have it in their address.
  The name is encoded as in a URL, in both places, as a header holds ASCII only and a task may have another name.
  Neither is an argument of a tool, so the model never writes them, and a report never says its run. They are no
  credential either: the tools of the agents take none. `run` of `task_journal` is an argument, which names a run to read, never the
  agent's own.
- **`task_journal` gives the journal of a run, in parts**, as the answer of a tool has a limit too. With no `run`, it
  reads the agent's own, which flow knows from `X-Flow-Run`. With the name of a run, it reads that one, under way,
  ended or cleaned, as `runs_journal` finds it, a cleaned run by the last part of its folder in `cleaned/`, such as
  `{"run": "flow-12", "to": 40}`: an agent that takes up the work of another run reads what it did. A name that no
  run has is refused, and the refusal names it. It only reads: the agent still reports to its own run alone, and a
  limit on what it reads would protect nothing, as it can read the files of the runs. Its own run must still be in
  the list. It reads no `X-Flow-Conversation`: a read changes nothing, and an agent that another task asked reads too.
  The rest is the same for any run. With neither `to` nor `points`, it gives the index from
  `from`, 1 by default: for each entry its `n`, `from`, `at`, the task and outcome of a report, and `first`, the first
  line of its summary, of the maintainer's words or of why a conversation was lost, cut with `…` past 200 characters.
  With `to` or `points`, it gives whole entries from `from` to `to`, the last entry by default: a `to` past the last
  entry reads to the end. With `points`, a list of kinds, it gives only the reports that hold a point of one of them,
  each once, with its points of those kinds only, in their order, as `runs_journal` does: an empty list is none. A
  call writes it as a list, such as `{"to": 40, "points": ["question", "finding"]}`, and the query repeats its key,
  as in `?points=question&points=finding`; a lone text is a list of one kind. A kind with a comma, such as
  `"question,finding"`, is refused, with a 422 that says to give each kind apart: no kind has one, and it would match
  nothing, both here and in `runs_journal`. An answer holds 32 KiB of JSON at most, `BUDGET` in
  `src/core/src/journal.rs`, but its first item is always whole, so an entry over it comes alone and is never cut.
  `next` is then the `n` to give as `from` for the rest, with the other arguments the same; it is left out when nothing
  is left. A range that holds no entry gives an empty part. An agent of a cleaned run is not served: its run is gone.
- **`runs_journal` gives the journal of any run in the same parts**, with the same arguments and the same rules, in one
  function of the server: the answer of a tool has a limit for the user's session too. It reads a cleaned run as
  well, by the name of its folder in `cleaned/`.
- **`runs_start` puts a run in the queue**, so the maintainer can give many at once. The oldest one starts as soon
  as there is a place. Its worktree is made only then, so it starts from a main that has the merges before it.
- **A run that asks leaves its place**, else a question at night would stop the queue. With its answer it goes on at once,
  even over the number: the maintainer does not wait.
- **A run that is paused at the task of an agent keeps its place.** What paused it, such as a limit of the API, may
  pause each one: the rest of the queue then waits, in place of starting and failing in turn. A stop of the run frees
  its place. After a restart, it has it until it asks or ends. One paused at its forge task takes none: see "The wait
  for the merge".
- **`runs_set_parallel` changes the number while flow runs.** It is kept in `parallel`, in the folder of the runs, until
  the maintainer wants the one of the settings again. A smaller one stops no run, and 0 keeps the queue from going on.
- **flow makes the worktree of a run**, through Orca, on a branch with the name of the run, such as `flow-12`. The
  maintainer can give one of theirs to `runs_start` instead: flow never removes it. Two runs never work in one worktree.
- **It starts from the last state of main**: flow fetches first, as Orca 1.4.310 starts from what the repository knew.
- **It is removed when the maintainer cleans the run**, with `runs_clean`, without force, or once it has ended after the
  merge of the pull request of its forge task. Until then, a run that ended waits for them, with no agent and no place:
  its pull request may go on, and a run sent to a state after its end goes on in its worktree. A run whose last task is
  a forge task does not end there: it waits for the merge of its pull request, as "The wait for the merge" says. Of any
  other run, flow does not guess from git, nor from the forge, whether the user is done with it. One with changes in no
  commit stays, and so does the run: `runs_clean` says why, and is called again once they are in a commit. Its branch
  goes only when it is merged. After `runs_stop`, all stays, until `runs_clean` too.
- **A cleaned run leaves every list**: `runs_join`, `runs_list` and the page. Its folder, with its journal, goes to
  `cleaned/`, in the folder of the runs, where flow does not look for runs. `runs_journal` still reads it, by the name
  of its folder there. A new run of its subject never takes its name, which is the one of its branch: Orca keeps a
  branch that is not merged. `runs_clean` refuses a run that is not over: `runs_stop` comes first. A stopped run keeps
  the worktree that flow made too: no other run has it until the clean.
- **A run that is over is opened without its workflow**, when its files are gone or wrong: it needs it only to go on,
  and `runs_restart` reads it again then, and says why when it cannot. It is listed, and keeps its worktree, until the
  clean. One whose own file cannot be read is left out, and told at each start of flow: `runs_clean` still removes the
  worktree that its file names, when flow made it, and puts its folder away.
- **A worktree that cannot be made pauses the run**, such as for a repository that Orca does not have.
- **The maintainer is told in the last session that called `runs_join`**: a question, a pause, the end of a run. What
  waits already is told as it joins, a run that ended too, until they clean it. With no session, flow goes on and nobody is told.
- **It is the mail of Orca, sent by the session to itself**, as a mail needs a terminal that sends it. It waits while the
  maintainer types. A text typed in their terminal would be sent with what they have begun to write: tried in Orca
  1.4.310.
- **The news go through the trait `Channel`**, and `OrcaMail` is the one channel.
- **flow does not start when a run that is not over cannot be opened**, such as after a mistake in its workflow: its agent
  may still be at work, and nobody could stop it.

## The page

flow serves a page for a browser, in `web/`, when `page` names its folder. It draws each workflow: its states, the ways
out of each one and their guards, and the tasks that are asked, with who asks them and how many times, as the files are
now. flow does not start when that folder has no `index.html`, as before the page is built: it says so before it opens
the runs.

- **It reads the routes of the group `Workflows`**, which `Api` serves under `/api`, and which are tools of the
  user as well. They take an optional token, as "The tools" says, and only read: the page sends none, and a page
  of any site may send to them.
  It cannot read the answer, which has no CORS header. The tools stay at `/mcp`, and refuse a browser.
- **Its routes answer a `Host` of this machine only**, as every route under `/api`: `localhost`, or an address of
  loopback. A site whose name was made to lead to 127.0.0.1 would be of the same origin as flow, and could read the
  workflows and the paths that a refusal gives. Its `Host` is its own name, and it gets a 403.
- **Its TypeScript is written from the contract**: the binary `openapi` of `flow-api` prints the OpenAPI
  document of `Page`, and orval writes the hooks of TanStack Query from it. Neither is committed. `Page` is
  only that document now, all `GET`, which a test holds: `Api` serves its routes.
- **Its stack is Hangar's**: Vite, React with its compiler, TanStack Router and Query, Tailwind and shadcn, Paraglide
  for the words, Vitest with msw, oxlint, ESLint and Prettier. React Flow draws the workflow, on the layout of dagre,
  as mermaid does. [`web.md`](web.md) says how to work on it.

## The let expressions

To CEL, `findings` is a variable like another. `Program::references().variables()` lists the variables of an expression:
flow evaluates those that are a `let` first, then adds them to the context. So:

- a `let` can use another, in any order, and is evaluated only when a guard needs it;
- it has no parameter: it is a value, not a function;
- it must never fail, as it is evaluated before the expression that uses it: a test there, such as `has(p.detail) &&`,
  does not protect it. So `p.detail` read with no `has` is not a `let`;
- flow refuses, when it reads a workflow, a `let` that uses itself, and a name that is neither a `let` nor one flow
  gives.

When an expression has no value all the same, such as `p.detail` read with no `has`, flow takes no transition, and says
which expression and why.

It also compares the keys that an expression reads with the form of the memory and of the points. CEL finds
`report.outcom` only when it evaluates it.

**A key left out must not become `null`**: `has(p.detail)` is true for a `null`. A struct whose `detail` is an
`Option<String>` gives one, unless the field has `#[serde(skip_serializing_if = "Option::is_none")]`. The raw JSON has the
same trap when an agent writes `"detail": null`. So flow reads the report into its type, where such a `null` is a key
left out, and writes that type to the journal, never the agent's JSON.

## The cases

`cases.toml`, next to `workflow.toml`, holds what the crate `flow-test` checks of a workflow, which the tests of
`flow-core` call. flow itself never reads it, and no test of the engine reads a workflow of `workflows/`: a change of a
workflow changes its folder only.

| Key | What it is |
| --- | --- |
| `stuck` | the task that asks the maintainer what to do when the run goes round. Left out, the workflow has none |
| `most` | the most tasks before the maintainer is told, when each look finds something: 100 when left out |
| `[[case]]` | `state`, `journal`, and `expect`, the `id` of the line that the run takes from that state |
| `[[value]]` | `of`, an expression, `journal`, then `has` and `lacks`, the texts that it gives and those that it does not |
| `[[report]]` | `journal`, `report`, a report that comes after it, and `refused`, every point that breaks a rule of the workflow, in their order: none when it is taken |
| an entry of `journal` | a report, `{ task = "check" }`, with `outcome` (`done` when left out), `head` (1), `points`, and `answers`, the agent whose question it answers: the agent of a task whose `asks` names it, with a report `done` or `nothing_to_do`; or `{ sent = "Write" }`, the maintainer sending the run to a state, with `says`, their words; or `{ says = "x" }` alone |
| a point | a point of a kind of the workflow, `{ kind = "finding", id = "F1" }`. A required key left out takes `x`, `[]`, or the first of its values, except a `ref`, which the case writes. A point that the kinds refuse makes the case wrong. In a `journal`, which is as flow kept it, an `id` written is taken as it is, and one left out of a report `done` or `nothing_to_do` is the one that flow would give. A `ref` or a `refs` names a point of an entry before it, else the case is wrong. The `report` of a `[[report]]` has its ids given and checked first, as flow does, and its `ref` and `refs` too: an `id` or a value that names no point makes the case wrong |

```toml
most = 6

[[case]]
state   = "Check"
journal = [{ task = "write" }, { says = "x" }, { task = "check", points = [{ kind = "finding", id = "F1" }] }]
expect  = "C2"

[[case]]
state   = "Write"
journal = [{ task = "check", head = 2, answers = "writer" }, { task = "write", head = 2 }]
expect  = "W2"
```

`cargo test -p flow-core --test cases` goes through the cases of each workflow, and gives every one that is wrong, with
its workflow, its number and its state. The simulation then goes through random runs of each workflow, with made-up
reports, whose points it draws from the kinds of the workflow, each checked as a real one, and drawn again when the
rules of the workflow refuse it, as an agent mends it, then kept with the ids that flow gives. A key of the form `id` is
most often left out, and else names a point of its kind that exists, never twice in a report. A `ref` names a point of
its kind that exists, and with none the point is left out, or only the key when it can be; a `refs` names some of them,
none maybe: each prompt is filled, in a new conversation and in a kept one, and fails when it gives two reports of the
same task, as the journal grows with the run and a prompt has 120 KiB at most. Each made-up report has the summary
`the summary of entry #12.`, which names its entry, so the check finds the reports that a prompt gives. Each run ends,
or comes to the task of `stuck` more than 5 times, within `most` tasks when each look finds something. Before the report
of a task that has `asks`, its agent asks those tasks, now and then: each question is checked as a real one, the prompt
of the task asked is filled and must give it, and the answer is drawn and checked. When each look finds something, the
agent asks each task as many times as `asks` says, then once more, which flow must refuse. Each answer is a task in
`most`. Now and then, the maintainer sends a run to a state, even one that has ended. With `FLOW_RUNS`, each line of
`next` is taken at least once: the 40 runs of the default may not try one that only a long way takes. Both read
`workflows/`, or the folder of `FLOW_WORKFLOWS`, and `FLOW_WORKFLOW` takes one workflow only. The simulation goes
through no run unless `FLOW_RUNS`, `FLOW_SEED`, `FLOW_WORKFLOW` or `FLOW_WORKFLOWS` is given, as its runs take minutes:
`cargo test --workspace` leaves them out, and the CI goes through 300 of each workflow with `flow test`, in a job of
their own, when a commit changes `workflows/`, `src/core/`, `src/api/`, `src/test/`, `src/server/`, the root
`Cargo.toml`, `Cargo.lock` or `.github/workflows/ci.yml`. `flow test <folder>` does the same as the two tests for the
workflow of one folder, with `--runs` and `--seed` in place of `FLOW_RUNS` and `FLOW_SEED`: who has the binary needs
neither the sources nor Rust.

A report of a forge task is written in `cases.toml` as any, as
`{ task = "publish", points = [{ kind = "blocker", on = "check", name = "test" }] }`. The simulation draws the reports
of a forge task too: blockers of drawn `on` and `name`, with the ids that flow gives, and none now and then, as at the
merge. It fills the text of the task as a prompt, with the same check of two reports. A made-up report of an agent may
carry a `reply` to an open blocker `on = thread` or `on = review`, and never a blocker.

## The maintainer

| The run | A message of the maintainer |
| --- | --- |
| has an agent at work | goes to that agent at once |
| waits on an agent's question | is the answer, and goes to that agent |
| is paused, and the agent of its task is still there | goes to that agent, and the run goes on |
| is paused, and that agent has ended, never got its task or has reported it | is refused: restart the task or stop the run |
| is in the queue | is refused: no agent is there |
| waits for its pull request, `waiting` or `ready` | is refused: no agent is there |
| has ended | is refused, and flow says so |

The maintainer can also stop a run at any time, or send it to a state: see "A run sent to a state".

No message is ever kept for later, and no guard reads its text: the agent does. All that the maintainer says is in the
journal, and a prompt gives it with `{{all.maintainer}}`: else an agent that checks reports as missing what the
maintainer dropped.

### A run sent to a state

`runs_restart` with a `state` of the workflow, and the maintainer's words, has the run go on at that state, with its
journal: to take again a run that ended, at a later step, or to send one back. The run does the task of the state.

- **The journal says it first**, with an entry that has `state`: a guard reads in `last.maintainer` that the run was
  sent there. The run
  does not act on the report of the task that it leaves.
- **The agent of the task is told**, after its prompt, whatever the workflow: that the maintainer sent the run there,
  that no step of it led there, and what is above is what the run holds so far, then their words, or that they said
  none. flow adds it to each prompt of the task until it is over, as when its agent is started again. When flow stops
  between that entry and the run at its state, it puts the run there at its next start: paused, as its agent may have
  been stopped, in the queue after its end, or ended at a state that ends the run. A forge task is told nothing, as no
  agent reads it.
- **A run at work, asking or paused has its agent stopped first**, as `runs_stop` does: when one cannot be stopped, the
  run is paused at its state, and nothing is written. An agent that keeps its conversation stays, as when the run leaves a
  state, unless it was on the task with no report: its process is then stopped, and a new one goes on with its
  conversation.
- **A run that ended goes back to the queue**, at the place that it had in its order: before the runs put there after
  it, so a run sent back in the morning does not wait for the work of the day. It works once it has a place. A run sent
  to a forge state takes none: its task starts at once. flow reads its
  workflow again, as for any run put in the queue, and the run goes on in the worktree that stayed, so in its pull
  request. A worktree of the maintainer was never removed: the run takes it back, unless another run has it now.
- **A worktree that is gone, as removed by hand, is not made again**, as it would not have the work of the run. flow
  forgets one that it made for a run that ended, which then does not go on. At the start of a task, it pauses the run.
- **A run in the queue stays there**, at its new state. A stopped run does not go on.
- **No report led the run there**: `previous` is empty, with no task, no outcome and no point, in the prompt of the
  task as at its guards. A prompt or a guard that needs the report of a task reads `last.<task>`.
- **A workflow is right on the ways of its guards, and safe after a send.** Each expression has a value for any
  journal: flow checks its form when it reads it, and the simulation its value. It gives what it means on a journal
  that the guards make, which the cases hold. On a journal that only a send makes, the run ends or comes to the task
  that asks the maintainer, and each value that a prompt gives is what the prompt says it is, such as the findings of
  the last check: what the task does with it is in the maintainer's words.
- **A count of patience starts again when the maintainer decided**: how many times a loop went round with nobody told
  counts from the last send, or the last answer of the task that asks them, as
  `latest(last.ask, all.maintainer.filter(m, has(m.state)))`. A count of what happened, as whether there is an earlier
  check to compare with, reads all.
- **Words with no state are refused**: `runs_say` gives them to the agent. With no state, `runs_restart` starts the task
  of a paused run again, as in "An agent that stops".

### A question of an agent

The agent that knows the case asks, when its prompt or its task needs it: a task that cannot go on, or a choice that
is the maintainer's. flow has no state for a question, and asks none itself.

**A loop that may go round has a task that always asks**: a new agent has the reports, says what does not work, and
gives options. It is what keeps the loop from going round with nobody told. `stuck`, in `cases.toml`, names it: see
"The cases".

**When a run ends, the maintainer is sent the `summary` of its last report**: the prompt of the last task says what
they must find there. The run then waits for them, with no agent and no place in the queue: a change that they want
then is the run sent to a state, with their words.

A question ends the agent's turn, not its task:

1. The agent gives a `needs_decision` report with its questions, and stops.
2. flow asks the maintainer. The run stays in its state, and no guard is read.
3. The answer goes to the same agent, in the same conversation: it has kept its context.
4. The agent goes on with its task, and can ask again. Its `done` report is the one that the guards read.

So an agent stays open until its task is finished, even one that is new for each task.

### A question to another task

A task may ask another task of its workflow, rather than the maintainer: a team whose agents call on each other when
they see fit, under flow's control. The other may advise, or do a part of the work. The form of the team is the
workflow's: flow supposes no lead.

```toml
[tasks]
write = { prompt = "prompts/write.md", agent = "writer", asks = { check = 2 } }
check = { prompt = "prompts/check.md", agent = "reader", about = "A check of what you have committed, before you build more on it." }
```

- **`asks` names the tasks that the agent may ask while it does its task, each with how many times in one of its
  turns.** The count starts again when the task starts again from a state, and when the maintainer sends the run to a
  state. It is a number, not CEL: a question takes no line of `next`, so a run that asks still ends.
- **flow tells the agent whom it may ask**, after the prompt of its task: each task of `asks`, with its `about`, what
  it is for, and how many times are left in this turn. `about` is a sentence to the agent that asks, as the `about` of a
  kind of point is; left out, flow gives the name and the count only.
- **A task asked asks nobody but the maintainer**, and has another agent than the one that asks it, which would wait
  for itself.
- **The agent reports `needs_answer`**, with `question` points that all name the task with `to`, and stops. flow
  refuses one to a task that it may not ask, or has asked as many times as `asks` says in this turn: the agent goes on
  with what it has, or asks the maintainer. `needs_decision` stays the maintainer's, with no `to`.
- **flow starts the task asked**, or sends it to the conversation that its agent kept, with its prompt, then which task
  asks and the questions. The run stays at its state, `working`, and no guard is read.
- **Its report is the answer.** The journal keeps it with `answers`, the agent that asked, as it keeps the answer of the
  maintainer, and flow types it to that agent, which goes on with its task. Its own report that ends the task is the
  one that the guards read. A `stateless` agent is stopped once it answered.
- **The answer is a report of its task**: in `last.<task>` and `all.<task>`, with its `head` and its points, which the
  guards, the rules and the prompts read. "The check read the last commit and found no high" is
  `last.check.head == report.head && !last.check.points('finding').exists(p, p.severity == 'high')`. It is no step of
  the run: neither `report` nor `previous`.
- **Who has the run is read from the journal only**: the last question to a task, while no report that ends a task nor a
  send to a state follows it. One agent works at a time, as the one that asked has ended its turn.

While a task answers:

| What happens | What flow does |
| --- | --- |
| it asks the maintainer | the run is `asking`, and the answer goes to it |
| `runs_say` | goes to it, the agent at work |
| it crashes, stops with no report, or reports `failed` | pauses the run, as for any task. `runs_restart` starts it again, with the question |
| `runs_restart` with a state | stops it and the agent that waits. The entry `state` ends the question, and the counts of `asks` start again |
| flow stops, then starts | reads the journal: the task asked has the run, and its answer goes to the agent that asked |
| flow stops while it gives the answer | pauses the run, as the agent that asked may have it: its next report goes on, or `runs_restart` starts its task again |
| the answer cannot be given, as the runner fails | pauses the run. `runs_restart` gives the answer |
| the agent that asked has ended when the answer comes | a new process goes on with its conversation, with the answer as its first message. When it does not start, the run is paused, and `runs_restart` gives the answer. A `stateless` one pauses the run: `runs_restart` starts its task again in a new conversation, which reads the answer in `all.<task>` |

### An agent that stops

An agent can end with no report that a guard reads: it crashed, its terminal was closed, the API cut it, such as at a
limit, or its report is `failed`. flow then pauses the run and tells the maintainer why, with the last report. It is a
fact, not a question: flow starts nothing on its own. The maintainer either:

- **speaks to the agent**: when it has ended, and kept its conversation, a new process goes on with it, with the words
  as its first message. When that process does not start, the words are not in the journal, and the run waits for a
  restart;
- **restarts the task**: the same prompt, filled again, to a new process of the agent, which goes on with its
  conversation when it keeps it, else starts a new one. The run is still in its state;
- **stops the run**: its branch, its worktree and its pull request stay as they are.

A conversation that cannot be resumed starts anew, when the maintainer speaks as when they restart, and the journal says
so: see "The run".

An agent can also forget its report: it ends its turn, and its terminal stays open. flow asks it for the report, twice for
one task, then pauses the run with its last words. It asks for nothing:

- while a command or a subagent of the agent still runs, such as a wait for the CI, as its end wakes the agent. One that
  never ends, such as a server, hides an agent that forgot;
- while a turn that the agent planned is to come;
- at the end of the turn where the agent gave a report.

**A turn may also end while flow is stopped**, and nothing tells it later. So when flow opens a run again, whose agent has a
task with no report, it looks whether that agent is at rest, and then asks it for the report. This is the first of the two
times, and the end of the next turn goes on from there.

- **The look alone never pauses the run**, however many times flow starts again: an agent at rest may wait for a command,
  which only the end of its turn tells for sure.
- **One at work, one that asked the maintainer, and one whose run is paused are told nothing.**
- **An agent at work is looked at once more, a minute later**, unless flow hears of it before: Orca may not know yet that its
  turn has just ended. When Orca cannot say, or does not list the agent, flow looks again each minute.
- **A turn that ends during the look counts once**: the message answers it. One that the API cut pauses the run, as at any
  other time.

**flow writes to an agent that gave a report once that turn is over**, the next task as well as an answer, and waits 20 s
for it at most. Claude reads a message in the turn under way or in the next one, and no hook tells which: tried, with
`UserPromptSubmit` too. Asked for the report of a task that it had not read yet, a real Claude knew of no such task.
The run is busy meanwhile, but what reads it does not wait: the list of the runs, the view of one and its journal are
kept beside it, as the run last changed.

The agent of a paused run may still be there: after a limit of the API, `runs_say` goes on with it, in the same
conversation. When a command that it had started wakes it, its report is taken as if the run were not paused.

The journal keeps a `failed` report, but the memory does not have it: a task that failed counts for nothing in a guard.
