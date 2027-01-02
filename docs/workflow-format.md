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
6. **The engine names no forge.** A pull request and the wait for its checks are a task of a workflow: an agent does
   it, or flow itself when the task has `forge`, through a trait. The report says what was found, in the same form. flow
   merges nothing. See "The pull request, with no agent".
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
is read when the user writes it, lets it start or sends it to a state too: see "The tickets". It refuses:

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

A state that no line reaches is valid, as the maintainer can send a run there: see "A run sent to a state". A run that
ended may be at a state that its workflow no longer has: flow keeps it all the same, and checks only the state where the
maintainer sends it.

## The journal

One entry per report, per message of the maintainer, and per conversation of an agent that was lost,
numbered by `n`. An agent never writes it: flow does.

```json
{"n": 2, "from": "reader", "at": "2026-12-23T10:04:05Z", "report": {"task": "check", "outcome": "done", "head": "3e03...", "points": []}}
{"n": 3, "from": "maintainer", "at": "2026-12-23T10:06:12Z", "to": "writer", "words": "Drop this paragraph."}
{"n": 4, "from": "maintainer", "at": "2026-12-23T10:09:40Z", "answers": "reader", "words": "Keep the old title."}
{"n": 5, "from": "maintainer", "at": "2026-12-23T10:15:02Z", "state": "Check", "words": "Check it again, the last change missed the point."}
{"n": 6, "from": "writer", "at": "2026-12-23T10:21:37Z", "report": {"task": "write", "outcome": "needs_answer", "head": "3e03...", "points": [{"kind": "question", "to": "check", "text": "..."}]}}
{"n": 7, "from": "reader", "at": "2026-12-23T10:24:18Z", "answers": "writer", "report": {"task": "check", "outcome": "done", "head": "3e03...", "points": []}}
{"n": 8, "from": "writer", "at": "2026-12-23T11:02:51Z", "why": "the agent did not start: it ended at once: ..."}
```

An entry has `n`, `from`, the name of an agent, `maintainer`, or `flow` for the report of a task that flow does itself,
`at`, then a `report`, `words` or `why`. `at` is the time flow wrote the entry, in UTC, to the second. An older journal
has none. It is only shown: it is not in the memory, and no guard reads it. A message has `to` when the maintainer
speaks first, `answers` when it answers the question of an agent, or `state` when it sends the run to that state. Its
`words` are then empty when the maintainer said none. A report has `answers` too when it answers the question of an
agent: see "A question to another task". An entry `why` says that the conversation of the agent `from` was lost, and a
new one began: `why` is what the runner said, see "The run". The memory does not have it.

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
- **Only a report that is `done` or `nothing_to_do` is in it**: flow handles the others itself. The report of a task with
  `forge` is always in it, `done` or `failed`: a guard reads which one.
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
- `run` holds what only flow knows: `repo`, `subject` (the short name of the run), `brief` (what the maintainer asks),
  `worktree`, `branch`, `head`, `scratch` (a new folder), `language` (the maintainer's), `stateless` and `earlier`.
  Only a prompt reads it, between its own `{{` and `}}`: flow refuses it in a guard and in a `let`.
- **`run.earlier` names the earlier runs of the same repository and subject**, oldest first, the cleaned ones too, as
  `task_journal` and `runs_journal` take them: a run of the list by its name, a cleaned one by its folder in
  `cleaned/`. It is `[]` for the first run of a subject. flow finds them when the run starts for the first time, and
  keeps them with it. A run that never started is not named, as it did nothing to read. The engine only gives the names: what an agent reads there is the prompt's to say, such as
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

flow reaches an agent only through a `Runner`, in `src/core/src/runner.rs`, which joins two traits:

- **`Harness` is the program of an agent**: the command that starts it, in a new conversation or in one that it keeps,
  what it tells at the end of a turn with what flow answers, and the reading of its conversations. It does not know
  where the program runs. `Claude` is the only one, in `src/core/src/runner/harness/claude.rs`: what is particular
  to Claude Code is there.
- **`Host` is where that program runs**: start it, send it a message, tell whether it runs, whether it is at rest and
  when it ends, and stop it. It does not know which program it is. `Orca` is the only one, in
  `src/core/src/runner/host/orca.rs`: it runs each agent in a terminal, in the worktree of its run, through the program
  `orca`.

Neither makes a worktree: the trait `SourceControl` does. Each choice here was tried in Orca 1.4.310:

- **The terminal ends with its agent**, as flow runs `exec claude`. `orca agent launch` starts an agent with less work,
  but leaves a shell when the agent ends, and still says that it runs: the next message would be run as a command.
- **The title of a terminal ends with the name of its conversation**, such as `4thlabs/flow #12 write (3-write)`: by it,
  with `orca terminal list`, flow finds the agent that a cut start left, among the terminals whose process runs. The
  title given when the terminal is made stays when the agent sets its own. A tab that the user renamed is not found.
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
  to those of the user. When flow is not there, the agent goes on as if nothing were, and that end of turn is lost:
  flow makes up for it at its next start, see "An agent that stops".
- **Orca tells an agent at rest from one at work**, in `orca agent list`: its state is `done` once its turn is over, and
  `working` before, or while a command that it started in the background still runs. Tried in Orca 1.4.311. The file
  that Claude keeps cannot tell it: with such a command, it says that the turn is over.
- **A conversation that Claude does not have ends `claude --resume` at once**: the agent did not start, and flow begins
  a new conversation. Tried in Orca 1.4.326.
- **An agent has no other MCP server than flow**, with `--strict-mcp-config`: one that the user added could hold the
  tools that answer an agent.
- **An agent asks for no permission**: flow starts it with `--permission-mode bypassPermissions`, as nobody is at its
  terminal to allow a command. So it can run anything that the user of flow can. It has no dialog and no plan mode
  either, which would wait for somebody: it asks by its report.
- **The harness reads the conversation of an agent**, with `Harness::read(worktree, id, reading)`: the one that the
  program of the agent keeps under the id that flow gave, in parts: the one that begins at a place, the one that ends at
  a place, or the last one. It reads it once the agent has ended too, and a conversation that is not written yet is an
  empty part. The types are flow's own, in `src/api/src/conversation.rs`: a text of the model, a tool with its name and
  what it was given, as its JSON text in the order that the program keeps, any tool, known or not, what it gave back,
  the change of a file that it made, the path of the other files that it changed, the words that the agent got, and the
  end of a turn. Each entry has the time of the program, and a place, unique and growing, for its order only. A part has
  `first`, the place where it begins, 0 when nothing is before it, and `next`, where it ends. These and 0 are the only
  places to read from or before: another one is refused, and the client reads from 0, or the last part again. The
  harness says `by: flow` of every word: the engine says which are the user's.
- **Claude keeps each conversation in a file**, `<config>/projects/<folder>/<id>.jsonl`, where `<config>` is
  `CLAUDE_CONFIG_DIR`, else `~/.claude`, and `<folder>` is the real path of the worktree, its links resolved, with each
  character that is not an ASCII letter or digit written `-`. flow keeps that real path when the agent starts, so that a
  link that is gone since still finds the file. A name past 200 characters is cut by Claude, which adds a hash: flow
  then looks for the file in the folders whose name begins the same. The reading of that file is in
  `src/core/src/runner/harness/claude/transcript.rs`. It holds a JSON object on each line, appended as the
  conversation goes, after a resume and through a compaction too, with no line written twice.
  flow takes the messages of the user and of the model, and leaves out the rest: the lines of the program's own, the
  thinking of the model, the summary of a compaction, the messages of the program such as the notice that a command
  ended, and the work of a subagent, which is in a file of its own: its tool call and its result are in the
  conversation. Claude takes a long text that reaches its terminal as a paste, and keeps it between two tags of its own,
  with a blank line around them: flow takes these off, and gives the words as they were sent. Its format changes with
  the versions of Claude: a line or a field that flow does not know is skipped, and nothing in a line fails a run. A
  place is the offset of a line in the file and the index of the entry in it. A part reads at most 256 KiB, past its
  first line, which it reads whole, and never splits a line: one that is half written is read again once it is whole. A
  line over 16 MiB is skipped. A part read from its end ends at the place given, or after the last whole line of the
  file, and begins at the earliest line from which it holds 256 KiB at most, one whole line at least: flow looks for it
  in those bytes, and further back only for a longer line, so that it costs what the part holds, however long the file
  is.
- **The change of a file comes as a patch**, in the form of `git diff`: from a line `diff --git a/<path> b/<path>`,
  `--- /dev/null` for a new file, `+++ /dev/null` for one removed, then its hunks, with the counts of its lines added
  and removed. Claude gives it for a tool that edits or writes a file, and for a command that changed files, of which it
  gives the change of 5 at most, counts the others, and names them all: these come as paths, after the changes. Its path
  is relative to the worktree when it is in it.
- **The user opens each repository once in Claude Code**, to trust it: its worktrees are then trusted too. Else the
  agent does not start, and flow says what its terminal asks.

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

It has a folder of its own:

| In the folder | What it is |
| --- | --- |
| `journal.jsonl` | the journal |
| `run.json` | what flow needs to go on after a stop: the state, its agents, the last report that it acted on, the link of the pull request that it opened at the state, and since when the run is in its status |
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

flow looks at the pull request every minute, and every 5 minutes once it is ready. At each look, in this order:

1. When it is merged or closed, the task is over, or the run is stopped.
2. flow fetches, puts the branch on the last state of the default branch with a rebase, and pushes it when something
   changed. So it follows the default branch as this one moves.
3. At the first look, flow opens the pull request, or gives its text to the one that is open for the branch.
4. flow reads the conflict and the checks. What it has just pushed is read at the next look.

| What flow finds | The run | What flow does |
| --- | --- | --- |
| a check that is not over, or none yet | `waiting` | looks again |
| every check is green, or none came in the 5 minutes after the push | `ready`, with the link | tells the user, once, and waits for the merge, which is always theirs |
| a red check, a conflict, or a branch that git refuses to rebase or to push | as the workflow says | ends the task: its report is `failed`, and its `summary` has the conflict, or each red check with its link and the end of its log, or the message of git |
| it is merged | as the workflow says | ends the task: its report is `done`, and its `summary` has the link |
| it was closed | `stopped` | stops the run, and leaves the branch and the worktree |

- **All the checks count**: flow does not read which ones are required.
- **The run has no agent and takes no place.** The user sends it back with `runs_restart`, a state and their words:
  `runs_say` is refused, as no agent is there.
- **The user is told again that it is ready** after a pause, after flow starts again, and when the run comes back to the
  state. They are not told that the run stopped when they closed the pull request.
- **What only the user can settle pauses the run**, with why: a host that flow does not know, a token that is missing or
  refused, a text whose first line is empty, or an hour with no answer from the remote or the forge: flow tries again
  at each look meanwhile.
- **After a restart of flow, the task starts again from its beginning**, and finds the pull request that is open.
- **A branch with a merge commit is `failed`**: a rebase would drop it, with the work that it holds.
- **flow sees that the pull request was closed only while the run is at that state.** Closed while an agent mends the
  work, it is not open any more when the run comes back, and flow opens another one.

flow reads no comment, no thread and no review, answers none, and waits for no bot. The user reads them, and sends the
run back with their words when they want. A workflow that wants an agent on them has one. So nobody from outside gives
work to an agent. flow knows nothing of the issues either.

The merge that flow sees ends the task, and frees no ticket: the user says it with `runs_merged`, once the run is over,
as for any other run. See "The tickets".

The engine reaches the code of a run through the trait `SourceControl`, and the forge through the trait `Forge`, and
names no implementation. `SourceControl` makes the worktree of a run, reads its changes, brings its branch up to date,
pushes it, and removes the worktree. It has two implementations:

- **`OrcaWorktrees` is the one of `flow serve`**, as the agents run in Orca: Orca makes the worktrees and removes them,
  and git does the rest.
- **`Git` does it all with git alone**, for a flow without Orca. It is given the folder of the worktrees and the clone
  of each repository. It fetches, then makes the worktree with `git worktree add`, in a folder named after the clone.
  When the name is taken, by a branch or a folder, git refuses: flow gives its message, and tries no other name. It
  removes a worktree without force. The branch that has the name of the worktree goes only when the default branch of
  `origin` has all its work, and never another one that an agent checked out there.

GitHub is the one forge. The host of the remote `origin` says which forge it is, and the settings name the variable of
its token, under `[forges]`: see "The tools". flow pushes with the credentials that git has, not with that token.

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

[forges."github.com"]    # for the tasks with `forge` alone: left out, flow has no token
token_env = "GITHUB_TOKEN"
```

`token_env` is the name of the environment variable that holds the token of the forge, never the token. flow reads the
variable only at a task with `forge`: it starts when it is not set, and the run is then paused, with why. The token is in
no journal, no log and no prompt. It is in the environment of flow: whoever runs a command as the user of flow, as its
agents do, can read it there.

Each tool is a route of the contract, in `src/api/src/api.rs`. There are two paths:

| Path | For | Tools |
| --- | --- | --- |
| `/agent/mcp` | the agents | `task_report`, `task_journal` |
| `/mcp` | the maintainer | `workflows_list`, `workflows_show`, `runs_join`, `runs_parallel`, `runs_set_parallel`, `runs_start`, `runs_list`, `runs_show`, `runs_journal`, `runs_say`, `runs_restart`, `runs_stop`, `runs_clean`, `runs_tickets`, `runs_add_ticket`, `runs_change_ticket`, `runs_merged` |

The program of an agent tells the end of its turns at `/hooks/turns/<conversation>`, as a new agent may have the name of
the one before it. It is declared as a route too, in `src/api/src/hooks.rs`, and is no tool: the agent does not see it.
What comes there and what flow answers are JSON in the form of that program, which its `Harness` reads and writes. What
is not in that form is a 400.

The tools of the user are the routes of `Api`, which are served under `/api` too, for a UI:

| Route | Tool |
| --- | --- |
| `POST /api/join` | `runs_join` |
| `GET /api/runs`, `POST /api/runs` | `runs_list`, `runs_start` |
| `GET /api/runs/{run}` | `runs_show` |
| `GET /api/runs/{run}/journal?from&to&points` | `runs_journal` |
| `POST /api/runs/{run}/say`, `/restart?state`, `/stop`, `/clean` | `runs_say`, `runs_restart`, `runs_stop`, `runs_clean` |
| `GET /api/tickets`, `POST /api/tickets` | `runs_tickets`, `runs_add_ticket` |
| `PATCH /api/tickets/{ticket}` | `runs_change_ticket` |
| `POST /api/runs/{run}/merged` | `runs_merged` |
| `GET /api/parallel`, `PUT /api/parallel?count` | `runs_parallel`, `runs_set_parallel` |
| `GET /api/events` | none: the changes of the runs, as server-sent events of `Change`, for a UI |
| `GET /api/runs/{run}/conversations` | none: the conversations of a run, for a UI |
| `GET /api/runs/{run}/conversations/{id}?from` | none: a part of a conversation, for a UI |
| `GET /api/runs/{run}/conversations/{id}/back?before` | none: a part of a conversation read from its end, for a UI |
| `GET /api/runs/{run}/conversations/{id}/events?from` | none: a conversation followed live, as server-sent events of parts, for a UI |
| `GET /api/runs/{run}/changes` | none: what the branch of a run changes against main, as `Changes`, for a UI |
| `GET /api/theme` | none: the theme of the settings, for a UI, in the group `Look` |
| `GET /api/terminals`, `POST /api/terminals` | none: the terminals of the user, for a UI, in the group `Terminals`, and opens one |
| `GET /api/terminals/{id}/output?from` | none: what a terminal prints, followed live, as server-sent events of `TerminalEvent` |
| `POST /api/terminals/{id}/input`, `PUT /api/terminals/{id}/size`, `DELETE /api/terminals/{id}` | none: types in a terminal, changes its size, closes it |
| `GET /api/workflows`, `GET /api/workflows/{workflow}` | `workflows_list`, `workflows_show` |

The tools of the agents are the routes of `Agents`, which are served as tools only: an agent's request is no request of
a browser, and needs no route.

- **Each route of `Runs` takes flow's token**, over HTTP and over MCP, the stream too: `#[auth(Bearer)]` on the group.
  So do the route of `Look`, the theme, and those of `Terminals`, which are no tools.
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
  cleaned, or a ticket written, changed or that no longer waits for the same runs, and `{"kind": "parallel"}` once the number changed. The client reads again what changed: a run that it no
  longer finds has left the list. Each change is sent after it is written, and the stream subscribes before it
  answers: a client that reads everything once it is answered misses none. The stream ends when the client is late by
  more than the 256 changes that flow keeps, or when flow stops: the client follows it again, and reads everything
  again.
- **The conversations of a run are for a UI, and no tool**: a long conversation would fill the context of a session.
  `conversations` lists each conversation that the run began, in order, of every agent, those whose task ended too: an
  agent that does not keep its conversation has one for each task. Each has its `id`, its `agent`, `began`, when its
  agent started, and `live`, while the process of its agent runs. flow keeps that list in `run.json`, with the worktree
  of each agent, and answers it with no call to the runner: a run that forgot its worktree, as removed by hand, still
  serves its conversations. A run kept by an older flow lists those that its kept agents go on with, with no time. A
  cleaned run is in no list, and its conversations are not served: a stream opened before ends once the run has left
  the list. An id that the run did not begin is a 404, and the runner is never asked for it.
- **A conversation is read in parts**, from `from`, 0 when it is left out. A `from` that is not 0, nor a `first` or a
  `next` that flow gave, is a 422. A part reads at most 256 KiB of the file and never splits an entry; it covers what is
  from its `first` to its `next`, and `more` says that whole lines are there already after `next`. `back` gives the part
  that ends at `before`, a place of the same kind, or the last part when it is left out, with the same bounds. The
  stream gives what is after `from`, in parts, at once, then each new part as the conversation grows: each event is a
  part with entries, never an empty one, with its `next`. A client whose stream was cut opens it again from the last
  `next` that it got, and neither misses an entry nor gets one twice. A read that fails after the answer ends the stream
  with its problem.
- **A UI opens a conversation at its end** with three routes together. It asks `back`, with no `before`, for the last
  part, and follows `events` from the `next` of that part. As the user scrolls up, it asks `back` with, as `before`, the
  `first` of the earliest part that it has, until `first` is 0. After a cut, it opens the stream again from the last
  `next` that it got. So no entry is missed, nor given twice. A part may hold few entries, or none, while its `first` is
  not 0, as the file holds many lines that are not shown: the UI then asks for the one before it. Going back, a result
  can come before the tool that it answers, which is in an earlier part: the UI matches them by the id of the tool.
- **flow sees that a file grew by reading it again**, every 250 ms, and at once while `more` says that more is there.
  With nobody reading, flow does nothing: a stream reads only while its client takes its events, with no task and no
  timer of its own. Each reader reads on its own: each reads the new bytes of the file and parses them, and, with no new
  bytes, costs one open and the read of one byte every 250 ms.
- **What is cut says so.** Each text holds 16 KiB at most, cut at a character, and its `left_out` says how many bytes
  were cut. A patch past 64 KiB is left out, and `added` and `removed` still count. The other files that a tool changed,
  whose change the program does not give, come in one `more_edits`, 100 paths at most, and its `left_out` counts those
  that are not named.
- **A conversation is served as it is, with nothing masked**, behind the token: the scrubber is for the logs alone, as
  on code it would change what the user reads, such as `let token = read_token(path)?;`. flow never logs the text of a
  conversation.
- **The user's words are theirs**: words that an agent got are `by: user` when they are the words of the user, sent with
  `runs_say`, as the journal holds them, or while they are being sent, or when the runner gave no answer, as they may
  have reached the agent. So are words that end with them after a blank line: a new conversation that begins with the
  user's words reads the prompt of its task first, in the same message. Every other one, such as a prompt of flow, is
  `by: flow`. So the words of `runs_say` are in the conversation once, as the user's.
- **`/api/runs/{run}/changes` says what the branch of a run changes**, for a UI: no tool, as an agent reads its own
  worktree. flow reads it from git, in the worktree of the run, without the lock of the run: a read never waits for an
  agent, and git takes no optional lock, so a `status` never holds the index while an agent commits. Its base is the
  last commit that `HEAD` shares with `refs/remotes/origin/HEAD`, or with `refs/remotes/origin/main` when the repository
  has no `origin/HEAD`, as the user's clone may not, or one that names a branch that is gone, as when the remote renamed
  its default branch. flow does not fetch for it, and every read of one answer is of the same two commits, `base` and
  `head`, even when the agent commits meanwhile. `files` are what the commits change, each with its patch, and
  `uncommitted` the paths that the worktree holds in no commit, tracked or not, with no patch. Every path is from the
  top of the repository, also when the worktree is a folder below it. A changed submodule is in them as any other path,
  whatever the settings of git or the `.gitmodules` of the repository say to ignore. The client gives the name of the
  run only: no path, nothing of its own reaches git. A run with no worktree, one whose worktree is gone and a repository
  with neither ref are a 409, as a 404 is a run that left the list.
- **Its answer is bounded**, as it travels whole as JSON and the UI parses all of it: 500 entries at most in each list,
  `left_out` counting the rest, at least, as a cut read cannot count what it did not read. A binary file is named only.
  A file whose patch is over 64 KiB, or over 2,000 lines added and removed, is folded, with its counts and no patch: no
  screen reads more. The patches of one answer total 1 MiB at most: flow stops git at that size, as one minified line
  can be many MiB, and the file whose patch was cut and those after it are folded. A file folded by its lines, such as
  a lock file, is left out of that read, with a pathspec of git's own path, from the top of the repository, so it spends
  none of it; but one whose path is a folder of another path is not, as its pathspec would leave out that path too, and
  none is left out when their pathspecs would be over 16 KiB, so that the command line stays bounded. One over 64 KiB
  in fewer lines still spends it. The lists stop at 4 MiB of git's output.
- **A patch shows under its own file only**: each piece of the read of the patch goes to the file whose paths its line
  `diff --git a/<old> b/<new>` names, as git writes them, and a piece that names no file of the list is dropped. Past
  git's rename limit, a read that leaves out the folded files may pair as a rename two files that the list names apart:
  when a complete piece names no file of the list, or a file that expected a piece before the cut of the read got none,
  flow reads the patch once more with no file left out, as the list saw them. A file that still has none is folded.
- **A terminal holds the shell of the user**, for a UI: the program of `SHELL`, or `/bin/sh`, with no argument, in the
  worktree of a run, `{"run": "flow-12"}`, or in a folder, `{"folder": "/home/you/flow"}`, by its absolute path. It is a
  pseudo-terminal, in `src/core/src/terminal.rs`, which knows neither the UI, the runs nor its program. It is no tool, of
  the user's session or of an agent, as it runs any command of the user's.
- **Its output is followed from a place**, the count of the bytes printed before it since its start. An event `output`
  has the place of its first byte, and its bytes in base64, 64 KiB at most: the next one is at that place plus their
  number. A client whose stream was cut, or a page that is loaded again, follows it again from there, and neither misses
  a byte nor gets one twice. The last event is `end`, with the code or the signal of the program. A terminal whose
  program ended stays in the list, with its output, until the user closes it. A stream that ends with no `end` is the
  one of a flow that stops.
- **flow keeps at least the last MiB of the output**, and the state of the modes that the rest left. From a place that
  is no longer kept, as for a client that is too slow, which never holds back the program, an event `skipped` comes
  first: the client resets its screen, writes the bytes of its `restore`, which count in no place, then goes on from its
  `place`, the first byte kept. `restore` puts back each private mode, `ESC [ ? <n> h` or `l`, in its last state, as
  programs set the other screen, the mouse or the paste between brackets at their start only, then gives the start of
  the sequence that the limit cuts. It holds neither colours nor text: flow is no emulator. What a program in full
  screen showed comes back when it draws it again, as at a change of its size: the same size sent again does nothing.
- **A client does not answer what was asked before it came.** An emulator answers the questions of programs, such as
  where the cursor is, and an answer to one that has ended is typed in the shell. `printed`, in the list and at the
  opening, says how many bytes the program has printed: a client reads it, then follows the output, and lets go the
  answers of its emulator to what is before that place.
- **A client types one request at a time**, and puts all that was typed meanwhile in the next one: two requests at once
  come whole, but in any order. One carries 1 MiB at most, as any request to flow. It is answered once the terminal has
  all of it, so a program that does not read makes the client wait, and nobody else.
- **A terminal ends as any terminal is closed**: its program gets `SIGHUP`, and is killed when it has not ended after
  5 s. So does each one when flow stops, all at once: none outlives flow, nothing of them is written on the disk, and
  none is found again. flow looks for no other process: a command that ignores `SIGHUP` by its own choice stays. When
  flow was started with `SIGHUP` ignored, as by `nohup`, its shells ignore it too: each is then killed after 5 s, and a
  command that it had started may stay.
- **Its shell gets the environment of flow, without its tokens**: neither `FLOW_TOKEN` nor the variable of `token_env` of
  each forge, and without what describes the terminal where flow was started, such as `COLUMNS`. Nor does it get what
  ties a program to the terminal of Orca or to the git repository where flow was started, such as
  `ORCA_TERMINAL_HANDLE` and `GIT_DIR`, which flow takes out of its own calls too. This is against a mistake only, as
  for the agents: who has a shell in the name of the user can read the environment of flow itself.
- **What is typed in a terminal and what it prints are never logged**, at any level, and a `Debug` of them shows how many
  bytes there are, not which.
- **Who has the token has a shell**, on both addresses: with `[ui]`, a machine that reaches the second one with the token
  runs any command of the user's, as it could already have an agent do.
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
  `workflows_show` gives one, with its states and their guards, its tasks with the tasks that each may ask, its
  agents, and its kinds of points, each with its keys, their forms and whether a point must give them, with no
  `question`: what the page draws, and what the UI reads the points of a run by.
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
- **`runs_start` puts a run in the queue**, so the maintainer can give many at once. The first one starts as soon
  as there is a place: the oldest, unless the user gave an order, as "The tickets" says. Its worktree is made only then, so it starts from a main that has the merges before it.
- **A run that asks leaves its place**, else a question at night would stop the queue. With its answer it goes on at once,
  even over the number: the maintainer does not wait.
- **A run whose pull request flow waits for takes no place**, `waiting` as well as `ready`. After the report of that
  task, it goes back to the queue, in its order, before an agent does its next one. When the user sends it to a state,
  it goes on at once, even over the number.
- **A run that is paused keeps its place.** What paused it, such as a limit of the API, may pause each one: the rest of the
  queue then waits, in place of starting and failing in turn. A stop of the run frees its place. After a
  restart, it has it until it asks or ends.
- **`runs_set_parallel` changes the number while flow runs.** It is kept in `parallel`, in the folder of the runs, until
  the maintainer wants the one of the settings again. A smaller one stops no run, and 0 keeps the queue from going on.
- **flow makes the worktree of a run**, through the trait `SourceControl`, on a branch with the name of the run, such as
  `flow-12`. Orca makes it while the agents run there. The user can give one of theirs to `runs_start` instead: flow
  never removes it. Two runs never work in one worktree.
- **It starts from the last state of main**: flow fetches first, as Orca 1.4.310 starts from what the repository knew.
- **It is removed when the maintainer cleans the run**, with `runs_clean`, without force. Until then, a run that ended
  waits for them, with no agent and no place: its pull request may go on, and a run sent to a state after its end goes
  on in its worktree. flow does not guess from git, nor from the forge, whether the maintainer is done with it. One with
  changes in no commit stays, and so does the run: `runs_clean` says why, and is called again once they are in a
  commit. Its branch goes only when it is merged. After `runs_stop`, all stays, until `runs_clean` too.
- **A cleaned run leaves every list**: `runs_join`, `runs_list` and the page. Its folder, with its journal, goes to
  `cleaned/`, in the folder of the runs, where flow does not look for runs. `runs_journal` still reads it, by the name
  of its folder there. A new run of its subject never takes its name, which is the one of its branch: Orca keeps a
  branch that is not merged. `runs_clean` refuses a run that is not over: `runs_stop` comes first. A run that never
  started needs no stop, as it has no agent and no worktree of flow: the clean takes it away. A stopped run keeps
  the worktree that flow made too: no other run has it until the clean.
- **A run that is over is opened without its workflow**, when its files are gone or wrong: it needs it only to go on,
  and `runs_restart` reads it again then, and says why when it cannot. It is listed, and keeps its worktree, until the
  clean. One whose own file cannot be read is left out, and told at each start of flow: `runs_clean` still removes the
  worktree that its file names, when flow made it, and puts its folder away.
- **A worktree that cannot be made pauses the run**, such as for a repository that Orca does not have.
- **The maintainer is told in the last session that called `runs_join`**: a question, a pause, a pull request that is
  ready, the end of a run. What waits already is told as it joins, a run that ended too, until they clean it. With no
  session, flow goes on and nobody is told.
- **It is the mail of Orca, sent by the session to itself**, as a mail needs a terminal that sends it. It waits while the
  maintainer types. A text typed in their terminal would be sent with what they have begun to write: tried in Orca
  1.4.310.
- **The news go through the trait `Channel`**, and `OrcaMail` is the one channel.
- **flow does not start when a run that is not over cannot be opened**, such as after a mistake in its workflow: its agent
  may still be at work, and nobody could stop it. A ticket whose workflow is wrong does not keep it from starting, as it
  has no agent: see "The tickets".

### The tickets

**A ticket is a run that is not started yet.** It has its name, its folder and its journal from the first day, so what
names a run names a ticket: when it starts, nothing is copied, and its name stays. `runs_tickets` gives them all, in the
order in which they start, those of the queue too.

- **A new ticket is to sort**: flow does not start it until the user lets it, with `to_sort: false`, so a session can write
  down many with no agent at work on them. A run given to `runs_start` is a ticket that may start at once, until it does.
- **A ticket is in the queue once it is no longer to sort, waits for nothing, and its workflow reads.** Until then,
  `runs_list` and `runs_show` do not give it, as they give what goes on: `runs_show` says that `runs_tickets` does.
- **`after` names the runs whose work must be merged before it starts**, started or not, or cleaned. `waits_for` gives
  those that are not merged yet. A ticket that would wait for itself, through others or not, is refused, as it would
  never start, and so is a name that flow does not know.
- **The user says that a run is merged, with `runs_merged`**: flow guesses it neither from git nor from the forge. The
  run is over, cleaned or not, and named as the tickets have it in `after`, by the name that it had in the list. It gives
  the tickets that go in the queue by it. An end, a stop or a clean releases nothing: the work may be in no merge, and
  what comes after it would start from a main without it.
- **A merged run that goes on after its end is merged no more**, as its new work is not: each ticket not started that
  comes after it waits again. It is also the way back from a merge said by mistake, for a run that ended. A new
  run that takes the name of an old one is not merged either.
- **The oldest starts first until the user moves a ticket**, with `place`: before another one, or last. flow then keeps
  the order, a new ticket goes last, and a run that goes back to the queue, after its end or after its pull request, has
  the place that it had.
- **A change comes before the start of the ticket, or after it**: the run starts with all of the change, or the change is
  refused, as the run is started, and nothing changes. It never starts with a part of it.
- **The workflow of a ticket is read when it is written, when a change gives its `run`, and when the user lets it start
  or sends it to a state**, so a mistake is told to who is there to mend it. A move, a new `after` or a return to sort
  reads nothing, and is never refused for a workflow that is wrong. As for any run of the queue, it is not read again
  when the ticket starts.
- **A ticket begins at the first state of its workflow**, unless the user sent it to another one with `runs_restart`: it
  stays there, with their words. So a first state that changed in its files is the one of the ticket once flow starts
  again, or a change reads them. A change that gives another workflow, or one that no longer has the state, is then
  refused, as the words were for that state: the user takes the ticket away, and writes another.
- **`runs_clean` takes a ticket away.** What comes after it still waits for it: the user changes their `after`, or says
  that it is merged, when its work was done elsewhere.
- **`tickets.json`, in the folder of the runs, keeps which ones are to sort, what each comes after, the order and the
  merges.** What a ticket works on is in its `run.json`, as for any run. When a change writes both, the ticket is to
  sort until all is written: a change cut halfway, by a stop of flow or a write that fails, leaves it to sort, and the
  user says the change again, and lets it start.
- **A ticket whose workflow is wrong when flow starts stays, and does not start**: its `problem` says why, as does the
  log. It is so when the workflow is gone too, or no longer has the state where the user sent the ticket. What the user
  said of it stays, as `to_sort`. Once the workflow is mended, a read of it takes the problem away: a change that gives
  the `run`, `to_sort: false`, a restart to a state, or the next start of flow. The user can also take the ticket away.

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

## The maintainer

| The run | A message of the maintainer |
| --- | --- |
| has an agent at work | goes to that agent at once |
| waits on an agent's question | is the answer, and goes to that agent |
| is paused, and the agent of its task is still there | goes to that agent, and the run goes on |
| is paused, and that agent has ended, never got its task or has reported it | is refused: restart the task or stop the run |
| is in the queue | is refused: no agent is there |
| waits for its checks, or is ready | is refused: no agent is there |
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
  been stopped, in the queue when it ended or was there already, or ended at a state that ends the run.
- **A run at work, asking or paused has its agent stopped first**, as `runs_stop` does: when one cannot be stopped, the
  run is paused at its state, and nothing is written. An agent that keeps its conversation stays, as when the run leaves a
  state, unless it was on the task with no report: its process is then stopped, and a new one goes on with its
  conversation.
- **A run that ended goes back to the queue**, at the place that it had in its order: before the runs put there after
  it, so a run sent back in the morning does not wait for the work of the day. It works once it has a place. flow reads its
  workflow again, as for any run put in the queue. Its work counts as merged no more, and the run goes on in the worktree that stayed, so in its pull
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

The journal keeps the `failed` report of an agent, but the memory does not have it: a task that failed counts for nothing
in a guard.
