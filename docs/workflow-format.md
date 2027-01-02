# flow: workflows as data, with no Rust to write

How a workflow of flow is written, and why it is so. This file holds the format, and nothing else:

- [`runs.md`](runs.md): how flow takes a run through a workflow, its journal, its queue, and the words of the user.
- [`agents.md`](agents.md): how flow starts an agent, writes to it and reads its conversation.
- [`server.md`](server.md): the settings, the tools and the routes.

## The goal

Write or change a workflow, guards included, without writing Rust. The engine is written once, and names no workflow,
state, task or guard.

## The decisions

1. **A guard is a [CEL](https://cel.dev) expression**, in the workflow's file. flow evaluates it, with no model. CEL has
   no side effect, always ends, and gives the same result for the same data.
2. **Guards are read in order: the first line that holds is taken**, and the last line has no guard. No case is left
   out, and a guard does not repeat the negation of the ones above. The cost: moving a line can change the loop.
3. **flow keeps the memory of a run, and a guard reads it, and nothing else**: the report that comes, the one before
   it, the last report of each task and all of them, and the maintainer's messages. flow rebuilds it from the journal,
   which stays the only truth, and a workflow writes none. See "The memory".
4. **`[let]` names an expression**, to use it again. It is flow's, not CEL's: see "The let expressions".
5. **flow validates a report when it arrives**, through an MCP tool: a wrong one is refused at once, with its problems,
   and the agent mends it. Beyond its form, flow checks what only it knows, such as `head`, the worktree's `HEAD`, and
   its points against the kinds that the workflow declares: see "The kinds of points". The rest is the workflow's, in
   the rules of its kinds: see "The rules of a point".
6. **The engine names no forge.** A pull request and the wait for its checks are a task of a workflow: an agent does
   it, or flow itself when the task has `forge`, through a trait. The report says what was found, in the same form. flow
   merges nothing. See "The pull request, with no agent".
7. **Only an agent asks a question**, with a `needs_decision` report to the maintainer, or a `needs_answer` report to
   another task of its workflow. flow writes none: it passes the question, and the answer to the agent. See [The
   maintainer](runs.md#the-maintainer) and "A question to another task".
8. **flow fills the prompts**, and what is between `{{` and `}}` is CEL too: see "The prompts".
9. **There is no judge.** A choice that takes a model is a task like another: an agent reads, and its report says. A
   guard then reads its outcome or its points.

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

The paths of `prompt`, of `forge` and of `system` start from the folder of the workflow.

| Key | What it is |
| --- | --- |
| `description` | what the workflow is for, in a sentence: the maintainer's session chooses by it |
| `first` | the state where a run starts |
| `[agents]` | for each one, `cli` (`claude`, the only one), `model` and `effort` (`low`, `medium`, `high`, `xhigh` or `max`). `stateless`, a new conversation for each task, is true when left out. `system`, the files added to its system prompt, can be left out |
| `[tasks]` | for each one, `prompt`, its file, and `agent`. `asks`, the tasks that its agent may ask and how many times in one of its turns, as `{ check = 2 }`, and `about`, what the task is for, to a task that may ask it, can be left out: see "A question to another task". Or `forge` alone, the file of a text: flow does the task itself, see "The pull request, with no agent" |
| `[let]` | a name for each expression. It can be left out |
| `[points.X]` | a kind of point of its reports: `about`, what it is, `keys`, and `check`, its rules. See "The kinds of points". It can be left out, for a workflow whose reports have none but `question` |
| `[state.X]` | `do`, its task, and `next`, its lines. With neither, the state ends the run |
| a line of `next` | `id`, `if`, the guard, and `to`, a state |

flow reads the whole workflow when a run is put in the queue, and again when flow starts. That of a run not started yet
is read when the user writes it, lets it start or sends it to a state too: see [The tickets](runs.md#the-tickets). It
refuses:

- an unknown key, and a state, a task, an agent or a file that does not exist;
- a state with only one of `do` and `next`, and an `id` used twice;
- a last line of `next` with an `if`, and another line without one;
- a `let` that uses itself, or has the name of something else, such as `report`;
- a task called `maintainer`: `last.maintainer` is theirs;
- in `asks`, a task that does not exist, one that has `asks` itself, one of the same agent, and 0 times;
- an `about` on a task that no task asks, and an empty one;
- a task with neither `forge` nor both `prompt` and `agent`, another key beside `forge`, and in `asks`, a task with
  `forge`, as no agent is there to answer;
- a name, a function or a key that does not exist, in a guard, a `let`, a rule or a prompt, such as `last.x` for a task
  `x` that the workflow does not have. A point has the keys of every kind, and `kind`;
- a kind of `r.points('a', 'b')` that the workflow does not declare, whatever its place, and a kind that is not a
  literal text;
- `since` of what is neither a report nor a message, `latest` of what is neither that nor a list of them, and `points`
  of what is no report, nor a list of them. CEL selects no key in a list: flow refuses `xs.points` there, and its
  points are `xs.points()`;
- a key of `[points]` whose form is wrong, and a kind `question` or a key `kind`, which are flow's own;
- a guard or a rule that cannot give true or false.

- **An agent is added only when its model, its effort, its system prompt or its `stateless` must differ.** What
  differs between two tasks is in their prompts. A `stateless` agent has a new conversation for each task: a check then
  never comes from the one who wrote.
- **A text says only what an agent would get wrong without it.** It does not repeat the rules of the repository, which
  the agent reads, nor the form of a report, which the tool that takes it gives.

A state that no line reaches is valid, as the maintainer can send a run there: see [A run sent to a
state](runs.md#a-run-sent-to-a-state). A run that ended may be at a state that its workflow no longer has: flow keeps it
all the same, and checks only the state where the maintainer sends it.

**A loop that may go round has a task that always asks**: a new agent has the reports, says what does not work, and
gives options. It is what keeps the loop from going round with nobody told. `stuck`, in `cases.toml`, names it: see
"The cases".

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
| `xs.points('a', 'b')` | the points of one kind or more of every report of the list `xs`, in the order of the journal: report by report, and in each its own order, not kind by kind, as `all.check.points('finding', 'reply')`. `xs.points()` gives them all |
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
- **Only a report that is `done` or `nothing_to_do` is in it**: flow handles the others itself. The report of a task
  with `forge` is always in it, `done` or `failed`: a guard reads which one.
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

The outcomes of an agent. The memory has the first two only: flow handles the others itself, in every workflow. The
report of a task with `forge` is `done` or `failed`, with no point, and takes a line of `next` with both.

| `outcome` | When | What flow does |
| --- | --- | --- |
| `done` | the task is done | takes a line of `next` |
| `nothing_to_do` | what the task asks was already so, and nothing changed | takes a line of `next` |
| `needs_decision` | the agent cannot go on without the maintainer | asks its `question` points, gives the answer to the same agent, and waits for its next report |
| `needs_answer` | the agent asks another task of its workflow | starts that task with its `question` points, gives its report to the same agent, and waits for its next report: see "A question to another task" |
| `failed` | the task cannot be done, `summary` says why | pauses the run: see [An agent that stops](runs.md#an-agent-that-stops) |

A point has `kind`, and the keys of its kind: see "The kinds of points". In a report `done` or `nothing_to_do`, a point
that leaves out its key of the form `id` is new, and flow gives it its id, as `F2` for the first one above, in a run
where the greatest id of a finding is `F1`.

A report comes only from the conversation that has the run: the one of the task under way, which is the task of the
state, or the task that its agent asked, until its answer. flow writes the name of each conversation in the settings of
its agent, as it writes its run, and the model never writes it. A report from another one is refused, saying that the
run is not at its task: its agent ends its turn and sends no other, as under another task its report would be taken for
that one. Nothing is kept of it.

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
  it, as `point 3, a reply: "answers" names no finding "F01", as their ids are F1, F2`;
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

[points.reply]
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
- **A workflow declares which key names which kind**, and flow checks only that the name exists. It never decides
  that two points are the same thing, such as a finding found again: that takes a model, so a task. The rules of a
  kind hold what the guards count on.

### The rules of a point

What a workflow wants of a point beyond its form is in the rules of its kind, under `check`: each one is a CEL
expression that a point of the kind must hold, and its key is what tells a point that does not. flow refuses a report
with each point that breaks a rule, after its own problems, in the order of the points, then of the rules, and the agent
mends it.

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

- Between `{{` and `}}` is a CEL expression, with the same names and `let` as the guards. A new value is a new `let`,
  with no Rust.
- `run` holds what only flow knows: `repo`, `subject` (the short name of the run), `brief` (what the maintainer asks),
  `worktree`, `branch`, `head`, `scratch` (a new folder), `language` (the maintainer's), `stateless` and `earlier`.
  Only a prompt reads it, between its own `{{` and `}}`: flow refuses it in a guard and in a `let`.
- **`run.earlier` names the earlier runs of the same repository and subject**, oldest first, the cleaned ones too, as
  `task_journal` and `runs_journal` take them: a run of the list by its name, a cleaned one by its folder in `cleaned/`.
  It is `[]` for the first run of a subject. flow finds them when the run starts for the first time, and keeps them with
  it. A run that never started is not named, as it did nothing to read. The engine only gives the names: what an agent
  reads there is the prompt's to say, such as `Earlier runs, to read with task_journal: {{ size(run.earlier) > 0 ?
  run.earlier : 'none' }}.`
- **`run.stateless` is true when the task starts in a new conversation**, which knows nothing of the run: its agent is
  `stateless`, or flow has no id of the conversation that it kept. Else the task goes to a conversation that has done
  the earlier ones, and its prompt need not give them again: so it is for an agent whose process ended, and which a new
  process takes on in its conversation. A new one gets the last report of its task, such as
  `{{ run.stateless ? last.write : [] }}`, and reads the rest of the journal with `task_journal`: a prompt says so.
- **A prompt gives one report of a task at most**, the last one, such as `last.write`, and the points that are still
  open: those of the last reports, or of the reports since one that the loop comes back to, such as
  `all.check.since(last.write).points('finding')`. The journal grows with the run, and a prompt has 120 KiB at most, as
  [The agents](agents.md) says, so a prompt that gives each report would stop a long run, and one that gives the points
  of every report grows with the run as it does. The rest of the journal the agent reads with `task_journal`, which its
  prompt names, and the points of the whole run with its `points`, one kind or more in one call. The simulation fails a
  prompt that gives two reports of the same task, such as `all.write`, `{{all}}` or `all.write.map(r, r.summary)` once
  the task has reported twice: see "The cases". It counts reports, not points: a point carries no marker, and a window
  such as `since(last.write)` lawfully gives points of several reports of one task, so the workflow keeps them to what
  is open. `previous` and `last.write` are one report only while `write` has answered no question since its step; after
  an answer they are two, and the simulation fails the prompt.
- A text goes in as it is, anything else as JSON. A value is never read again for `{{`: the text of a finding cannot
  fill a value.
- An expression ends at the first `}}`. flow checks it when it reads the prompt, as it does a guard.
- `report` is not in a prompt, nor in a `let` that it uses, as the report of the task has not come: flow refuses it
  there. `previous` is the one that led the run to the state, empty when none did: before the first report, as in the
  prompt of the first task, and when the maintainer sent the run there.
- When the maintainer sent the run to the state, flow says it after the prompt, with their words: see [A run sent to a
  state](runs.md#a-run-sent-to-a-state).
- When another task asks the task, flow says after its prompt which one asks, and the questions: see "A question to
  another task".
- After the prompt of a task that has `asks`, and after the words of the maintainer, flow says each task that its agent
  may ask, with its `about` and how many times are left in this turn: the prompt need not say it.

## The pull request, with no agent

A task with `forge` is done by flow itself, with no agent: it opens the pull request of the run, waits for its checks
and its merge, and gives it back to the workflow when it is red. Nothing requires it: a workflow can have an agent do
the same.

```toml
[tasks]
write   = { prompt = "prompts/write.md", agent = "writer" }
publish = { forge = "prompts/publish.md" }

[state.Publish]
do   = "publish"
next = [
  { id = "P1", if = "report.outcome == 'failed'", to = "Write" },
  { id = "P2", to = "End" },
]
```

The file of `forge` is filled as a prompt, and flow adds nothing to it: its first line is the title of the pull request,
and the rest its description. The prompt of the task that mends the work reads what is red in `last.publish.summary`.

How flow opens it, looks at it and ends the task is in [The pull request of a run](runs.md#the-pull-request-of-a-run).

## A question to another task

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

## A run that the maintainer sends to a state

The maintainer can send a run to any state of its workflow: see [A run sent to a state](runs.md#a-run-sent-to-a-state).
For its guards and its prompts:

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
`Option<String>` gives one, unless the field has `#[serde(skip_serializing_if = "Option::is_none")]`. The raw JSON has
the same trap when an agent writes `"detail": null`. So flow reads the report into its type, where such a `null` is a
key left out, and writes that type to the journal, never the agent's JSON.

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
| an entry of `journal` | a report, `{ task = "check" }`, with `outcome` (`done` when left out), `head` (1), `points`, and `answers`, the agent whose question it answers: the agent of a task whose `asks` names it, with a report `done` or `nothing_to_do`. The one of a task with `forge` is `done` or `failed`, with no point; or `{ sent = "Write" }`, the maintainer sending the run to a state, with `says`, their words; or `{ says = "x" }` alone |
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
`most`. The report of a task with `forge` is `done` or `failed`, and always `failed` when each look finds something: its
loop needs a limit too. Now and then, the maintainer sends a run to a state, even one that has ended. With `FLOW_RUNS`,
each line of `next` is taken at least once: the 40 runs of the default may not try one that only a long way takes. Both
read `workflows/`, or the folder of `FLOW_WORKFLOWS`, and `FLOW_WORKFLOW` takes one workflow only. The simulation goes
through no run unless `FLOW_RUNS`, `FLOW_SEED`, `FLOW_WORKFLOW` or `FLOW_WORKFLOWS` is given, as its runs take minutes:
`cargo test --workspace` leaves them out, and the CI goes through 300 of each workflow with `flow test`, in a job of
their own, when a commit changes `workflows/`, `src/core/`, `src/api/`, `src/test/`, `src/server/`, the root
`Cargo.toml`, `Cargo.lock` or `.github/workflows/ci.yml`. `flow test <folder>` does the same as the two tests for the
workflow of one folder, with `--runs` and `--seed` in place of `FLOW_RUNS` and `FLOW_SEED`: who has the binary needs
neither the sources nor Rust.
