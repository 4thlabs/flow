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
5. **`again` names the earlier finding that came back**: see "A bug that comes back".
6. **flow validates a report when it arrives**, through an MCP tool: a wrong one is refused at once, with its problems,
   and the agent mends it. Beyond its form, flow checks what only it knows, such as `head`, the worktree's `HEAD`, and
   its points against the kinds that the workflow declares: see "The kinds of points". The rest is the workflow's, in
   the rules of its kinds: see "The rules of a point".
7. **The forge is an agent's, a Sonnet of its own**: it pushes, opens the pull request, waits for the CI, and merges. The
   developer never merges its own code.
8. **Only an agent asks a question**, with a `needs_decision` report. flow writes none: it passes the question to the
   maintainer, and the answer to the agent. See "The maintainer".
9. **What keeps a pull request from being ready is a `finding`**, like one of a review: a conflict, a red job, an open
   thread. One task, `fix`, takes them all, and a workflow adds no kind of point.
10. **flow fills the prompts**, and what is between `{{` and `}}` is CEL too: see "The prompts".
11. **Only a `high` holds a review.** A review nearly always finds something. With no `high`, the branch goes to the pull
    request, which lists the `low` left. With one, the fix takes every finding of the review, `low` included. `ultra`
    does 3 reviews at most: a `high` of the third one gets its own issue (R2), and the branch goes to the pull request.
12. **There is no judge.** A choice that takes a model is a task like another: an agent reads, and its report says.
13. **An MCP tool is a route of the contract**, declared with [quoll](https://github.com/4thlabs/quoll) in `flow-api`,
    which serves it as a tool. flow has no MCP code of its own.
14. **The page of a browser only reads.** Its routes are those of `Page`, in the contract, all `GET`: flow asks for no
    password, and a page of any site may send to it. See "The page".

## The examples

The workflows of `workflows/` are examples, and the maintainer's own: flow depends on none of them, and another folder
of workflows works the same.

`ultra`, in `workflows/ultra/workflow.toml`, takes an issue to a green pull request, then to its merge when the
maintainer sends the run there. Its `cases.toml` gives the transitions that it takes in chosen cases, and the most tasks
that it does before it tells the maintainer: see "The cases".

`fast`, in `workflows/fast/workflow.toml`, is the same loop for a small change, with one review: no second one reads the
fix, and nothing is studied. The CI, the threads of the pull request and the maintainer, who sends it to the merge,
still hold it. What the review found and nobody fixed is listed in the pull request, `high` too.

`do` is the task sent when the issue enters the state. Each workflow has its folder, where the paths of `prompt` and
`system` start, next to `shared/`, which has what several of them use:

```text
workflows/
  shared/rules.md       the rules of every agent
  shared/prompts/       the prompts that several workflows use
  ultra/workflow.toml   the full loop of an issue
  ultra/cases.toml      its cases, for the tests
  ultra/prompts/        its own prompts
  fast/                 the loop of a small change
```

**Three agents are enough.** `dev` keeps its conversation from `code` to each `fix`. `general`, the same without
`keep`, has a new one for each task: a review never comes from the one who wrote the code. `forge` is a Sonnet. What
differs between the tasks is in their prompts, so an agent is added only when its model, its effort, its system prompt or
its `keep` must differ.

**A text says only what an agent would get wrong without it.** It does not repeat the rules of the repository, which the
agent reads, nor the form of a report, which the tool that takes it gives.

## The file

| Key | What it is |
| --- | --- |
| `description` | what the workflow is for, in a sentence: the maintainer's session chooses by it |
| `first` | the state where a run starts |
| `[agents]` | for each one, `cli` (`claude`, the only one), `model` and `effort` (`low`, `medium`, `high`, `xhigh` or `max`). `keep` is false when left out. `system`, the files added to its system prompt, can be left out |
| `[tasks]` | for each one, `prompt`, its file, and `agent` |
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
- a name, a function or a key that does not exist, in a guard, a `let`, a rule or a prompt, such as `last.x` for a task
  `x` that the workflow does not have. A point has the keys of every kind, and `kind`;
- `since` or `latest` of what is neither a report nor a message, and `points` of what is no report;
- a kind of `r.points(kind)` that the workflow does not declare;
- a key of `[points]` whose form is wrong, and a kind `question` or a key `kind`, which are flow's own;
- a guard or a rule that cannot give true or false.

A state that no line reaches is valid, as the maintainer can send a run there: see "A run sent to a state". A run that
ended may be at a state that its workflow no longer has: flow keeps it all the same, and checks only the state where the
maintainer sends it.

## The journal

One entry per report of an agent and per message of the maintainer, numbered by `n`. An agent never writes it: flow does.

```json
{"n": 2, "from": "general", "report": {"task": "review", "outcome": "done", "head": "3e03...", "points": []}}
{"n": 3, "from": "maintainer", "to": "dev", "words": "Drop this test."}
{"n": 4, "from": "maintainer", "answers": "general", "words": "Keep the old name."}
{"n": 5, "from": "maintainer", "state": "Review", "words": "Review it again, the fix missed the point."}
```

An entry has `n`, `from`, the name of an agent or `maintainer`, then a `report` or `words`. A message has `to` when the
maintainer speaks first, `answers` when it answers the question of an agent, or `state` when it sends the run to that
state. Its `words` are then empty when the maintainer said none.

No expression reads it: flow rebuilds from it the memory of the run, which they read.

What flow needs to go on after a stop, such as the task under way and its terminal, is kept apart: no guard sees it.

## The memory

flow keeps the memory of a run, and a workflow writes none. flow rebuilds it from the whole journal each time that it
reads an expression: for a guard, a prompt or a report that comes. So it keeps nothing that the journal does not say,
and a change of the workflow, a stop or a case of `cases.toml` reads it the same. A journal has some tens of entries,
which take far less time to read than a task. Expressions read it under these names:

| Name | What it is |
| --- | --- |
| `report` | the report of the task of the state: the one that comes, for a guard or a rule. A prompt does not read it, as it has not come |
| `previous` | the report before it: the one that led the run to the state |
| `last.<task>` | the last report of a task of the workflow, or an empty one when there is none |
| `all.<task>` | every report of a task, in order |
| `last.maintainer`, `all.maintainer` | the last message of the maintainer and all of them, each with `n`, `words`, and `to`, `answers` or `state`; the last is `n` 0 when there is none |
| `xs.points(kind)` | the points of a kind of every report of the list `xs`, in order, as `all.fix.points('fixed')` |
| `xs.since(r)` | those of `xs`, a list of reports or of messages, that came after `r`, a report or a message: their `n` is greater |
| `latest(a, b)` | the one of these reports or messages that came last: the greatest `n` |
| `r.points(kind)` | the points of a kind of the report `r`, as `report.points('finding')`: `r.points` gives them all |

- **A report has the `n` of its entry**, and an empty one has `n` 0, no task and no point. "Since" compares them: the
  maintainer spoke since the last review when `last.maintainer.n > last.review.n`, and the fixes since the last review
  are `all.fix.since(last.review)`: all of them when there is no review yet, as its `n` is 0.
- **`latest` gives the first of those that have the same `n`**, as two empty ones do.
- **Only a report that is `done` or `nothing_to_do` is in it**: flow handles the others itself.
- **A rule reads the memory before the report that comes**, which is `report`: `last` and `all` do not have it yet. A
  guard reads it once the report is there.

## The report

Every task ends with the same report, whatever the workflow: one JSON object, an envelope and a list of points.

```json
{
  "task": "review",
  "outcome": "done",
  "head": "3e03c9e42718473aa607252aab95aa4533f4c428",
  "summary": "Two findings, one high: the deadline of a call is lost on a retry.",
  "points": [
    {"kind": "finding", "id": "F3", "severity": "high", "again": "F1", "where": "src/client.rs:42",
     "text": "A retry drops the deadline.",
     "detail": "send with a 1 s deadline, the first try fails: the retry waits 30 s. Fix: pass the deadline to retry()."},
    {"kind": "follow_up", "where": "src/pool.rs:10", "text": "The pool copies the retry loop of the client."}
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
| `failed` | the task cannot be done, `summary` says why | pauses the run: see "An agent that stops" |

A point has `kind`, and the keys of its kind: see "The kinds of points".

What flow refuses, beyond a wrong form:

- an unknown key of the envelope;
- a kind, a key or a value of a point that the workflow does not declare, a key that is not of its form, and a required
  key left out;
- a `task` that is not the one sent;
- a `question` in a report that is not `needs_decision`, and a `needs_decision` with no `question`;
- a `head` that is not the worktree's `HEAD`. A `null` is refused too: two of them would be equal, and F0 would see no
  change of the code;
- a point that breaks a rule of its kind.

It does not check that a `fix` answers each finding. What the last review found and no report says `fixed`, `high` or
`low`, is in `{{left}}`: the pull request lists it.

A wrong form gives its first problem only, as serde does: an envelope with a key left out, a point with no `kind`, or
a key that is neither a text nor a list of texts. The rest is given all at once, each point by its place, from 1.

### The kinds of points

The kinds of points are the workflow's, in `[points]`: each has `about`, what it is, and `keys`, each with its form and
what it means. The agent reads them in its system prompt, after the files of its own, and the tool `task_report` is the
same for every workflow.

```toml
[points.finding]
about = "Something to fix."
keys.id       = "id: Its name, kept when the same one is found again."
keys.severity = "high | low: How much it weighs."
keys.again    = "text?: The `id` of the earlier finding of the same type."
```

- **A form is `text`, `id`, `texts`**, a list of texts, **or the values that the key takes**, two or more, as
  `high | low`. Then `:`, and what the key means, for the agent.
- **An `id` is a text that no other point of its kind has in the report**, as a rule checks it: in a report that a guard
  reads. A guard names a point by it. flow gives it
  with the place of a problem of the point, as `point 2, a finding "F1"`.
- **A form that ends with `?` can be left out**: a guard reads it with `has`. The others are required.
- **`question` is flow's own**: it asks the maintainer with it. Its keys are `text`; `options`, a list of texts, the
  recommended first; and `detail`, which can be left out. A workflow does not declare it.
- **What a key names is the workflow's**: flow does not know that the `id` of a `fixed` names the finding it fixes. The
  rules of a kind hold what the guards count on.

The kinds of `ultra` and `fast`:

| `kind` | What it is | Its keys |
| --- | --- | --- |
| `finding` | something to fix | `text`, `id` (of the form `id`), `severity` (`high` or `low`), `where`; `detail`. In `ultra`, `root`, the fix that would have prevented it, and `again`, the `id` of an earlier finding of the same type |
| `fixed` | a finding that the task was sent, and fixed | `text`, `id`; `detail`, its test |
| `departure` | what the issue or a finding says, what was done instead, and why | `text`; `id`, when it is about a finding; `detail` |
| `follow_up` | something seen outside the task, and left alone | `text`, `where`; `detail` |
| `answer` | the answer to a review thread | `text`, `where`, the thread's id; `detail` |

The keys after `;` can be left out. `where` is a file and its line, or what keeps a pull request from its merge: see
"The findings of a pull request".

### The rules of a point

What a workflow wants of a point beyond its form is in the rules of its kind, under `check`: each one is a CEL expression
that a point of the kind must hold, and its key is what tells a point that does not. flow refuses a report with each
point that breaks a rule, after its own problems, in the order of the points, then of the rules, and the agent mends it.

```toml
[points.finding.check]
"`again` is only on a `high`" = "!has(point.again) || point.severity == 'high'"
```

The agent reads `point 1, a finding "F1": \`again\` is only on a \`high\``.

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
- **A workflow with no rule takes any finding**, such as a `low` with `again`: `again` and `root` mean what its prompts
  and its guards make of them.

`ultra` has four rules of a finding, for "A bug that comes back": `root` and `again` only on a `high`, `again` names a
`high` of an earlier review, and a `high` with the `id` of an earlier `high` names it in `again`, else takes a new id.

### The findings of a pull request

In the state `PR`, `findings` is what the agent of the forge reports: all that keeps the pull request from its merge, once
the CI has ended, and the review of a bot when the repository has one. P1 sends it whole to the developer, in one `fix`. The prompt of `pr` says the form of each: a conflict,
a red job, an open review thread.

In `ultra`, the severity decides what follows the fix. After a fix of `low` findings alone, no review reads the code again
(F1), unless the maintainer spoke since the last one: no review has read what the fix makes of it. After 3 reviews, none
follows (F3). In `fast`, none ever does. A conflict and a red job are `high`, as their fix changes the code.

- The developer fixes what a thread asks, or says why not, and gives an `answer` point. At the next `pr` task, the agent
  of the forge posts it and closes the thread.
- The findings that the review left are not findings here: the agent only lists them in the description of the pull
  request, from `{{left}}`. As findings, they would go back to the developer.

## The prompts

```text
Fix issue #{{run.subject}} on the branch {{run.branch}}, in {{run.worktree}}:

{{to_fix}}

What the maintainer said: {{all.maintainer}}
```

- Between `{{` and `}}` is a CEL expression, with the same names and `let` as the guards. A new value is a new `let`, with no Rust.
- `run` holds what only flow knows: `repo`, `subject` (the issue), `worktree`, `branch`, `head`, `scratch` (a new folder)
  and `language` (the maintainer's). Only a prompt reads it, between its own `{{` and `}}`: flow refuses it in a guard and
  in a `let`.
- A text goes in as it is, anything else as JSON. A value is never read again for `{{`: the text of a finding cannot fill
  a value.
- An expression ends at the first `}}`. flow checks it when it reads the prompt, as it does a guard.
- `report` is not in a prompt, nor in a `let` that it uses, as the report of the task has not come: flow refuses it
  there. `previous` is the one that led the run to the state, empty before the first report, such as in the prompt of
  `code`.
- When the maintainer sent the run to the state with words, flow adds them after the prompt: see "A run sent to a state".

## The agents

flow reaches an agent only through the trait `Runner`: start it, send it a message, tell whether it runs, whether it is at
rest and when it ends, stop it. It makes the worktrees too. `Orca` is its one runner, which runs each agent in a
terminal, in the worktree of its run, through the program `orca`. Each choice here was tried in Orca 1.4.310:

- **The terminal ends with its agent**, as flow runs `exec claude`. `orca agent launch` starts an agent with less work,
  but leaves a shell when the agent ends, and still says that it runs: the next message would be run as a command.
- **An agent is known by its process**, the `incarnationId` of Orca. When an agent crashed, Orca may open a shell at its
  place, with the same tab and the same `ptyId`: flow sees that its agent has ended, and types nothing there. A handle
  that Orca no longer knows is looked for again by this process. When the machine of Orca restarts, the agents
  end: flow then pauses their runs.
- **The first prompt is a file**, given to the agent as it starts, so no shell changes the text. It has 120 KiB at most: a longer
  one pauses the run.
- **An agent has started once Orca sees it work.** Orca takes a message sent before, and the agent never gets it.
- **A message is typed** with `orca terminal send`. An agent at work reads it without stopping. The mail of Orca needs a
  terminal that sends it, and flow has none.
- **Orca tells when an agent ends**, with `orca terminal wait --for exit`, a crash too: flow does not ask again and again.
  Only at the start of an agent does it look, 4 times a second, until it works: Orca has nothing sure that tells it.
- **Claude tells when an agent ends a turn**, with its hooks `Stop` and `StopFailure`, which flow adds with `--settings`
  to those of the maintainer. When flow is not there, the agent goes on as if nothing were, and that end of turn is lost:
  flow makes up for it at its next start, see "An agent that stops".
- **Orca tells an agent at rest from one at work**, in `orca agent list`: its state is `done` once its turn is over, and
  `working` before, or while a command that it started in the background still runs. Tried in Orca 1.4.311.
- **An agent has no other MCP server than flow**, with `--strict-mcp-config`: one that the maintainer added could hold the
  tools that answer an agent.
- **An agent asks for no permission**: flow starts it with `--permission-mode bypassPermissions`, as nobody is at its
  terminal to allow a command. So it can run anything that the user of flow can. It has no dialog and no plan mode
  either, which would wait for somebody: it asks by its report.
- **The maintainer opens each repository once in Claude Code**, to trust it: its worktrees are then trusted too. Else the
  agent does not start, and flow says what its terminal asks.

## The run

A run takes one subject through a workflow, in a worktree for it alone. It has a folder of its own:

| In the folder | What it is |
| --- | --- |
| `journal.jsonl` | the journal |
| `run.json` | what flow needs to go on after a stop: the state, its agents, and the last report that it acted on |
| `prompts/`, `systems/` | what each agent was given |
| `scratch/` | a folder for each task, for what its agent writes out of the worktree |

- **A report is kept, then acted on**, in two steps: the agent does not wait for what comes next.
- **An agent that does not `keep` its conversation is stopped when its task is done.** One that does gets its next task as
  a message, or a new conversation when it has ended.
- **What fails between two tasks pauses the run**, as an agent that stops does: an agent that does not start, or cannot be
  stopped, a guard with no value. When the task was done, a restart goes on from its report, and does not do it again.
- **After a stop, flow opens the run again**: it acts on a report that it had no time to act on, then looks whether the
  agent is still there, and asks one at rest for its report. When flow stopped while it started an agent, the run is
  paused, as that agent may be there with flow not knowing it: it never starts a second one on its own.

## The tools

`flow serve flow.toml` serves the runs, on this machine only:

```toml
listen    = "127.0.0.1:4170"
workflows = "workflows"  # a relative path starts from the folder of this file
runs      = "runs"
parallel  = 2            # how many runs work at once
language  = "French"
orca      = "orca"       # the program of Orca
page      = "web/dist"   # the page it serves, if any
```

Each tool is a route of the contract, in `src/api/src/api.rs`. There are two addresses:

| Address | For | Tools |
| --- | --- | --- |
| `/agent/mcp` | the agents | `task_report` |
| `/mcp` | the maintainer | `workflows_list`, `workflows_show`, `runs_join`, `runs_parallel`, `runs_set_parallel`, `runs_start`, `runs_list`, `runs_show`, `runs_say`, `runs_restart`, `runs_stop`, `runs_clean` |

The hooks of the agents come to `/hooks/turns/<conversation>`, as a new agent may have the name of the one before it. They are declared as routes too, in `src/api/src/hooks.rs`, and
are no tools: the agent does not see them.

- **`runs_join` tells the session of the maintainer how to use flow.** The instructions of the server only name it, as the
  agents get them too.
- **`workflows_list` reads the files at each call.** It gives a workflow that flow refuses too, with its problems.
  `workflows_show` gives one, with its states and their guards: what the page draws.
- **An agent does not see the tools of the maintainer**: it could answer its own question, and flow would take it for the
  maintainer. It is against a mistake only: flow asks for no password, and an agent can run any command.
- **An agent gets its address as it starts**, with the name of its run in the header `X-Flow-Run`, of its tools and of its
  hooks. It is no argument of `task_report`, so the model never writes it, and a report never says its run. It is no
  credential either: flow has none.
- **`runs_start` puts a run in the queue**, so the maintainer can give many issues at once. The oldest one starts as soon
  as there is a place. Its worktree is made only then, so it starts from a main that has the merges before it.
- **A run that asks leaves its place**, else a question at night would stop the queue. With its answer it goes on at once,
  even over the number: the maintainer does not wait.
- **A run that is paused keeps its place.** What paused it, such as a limit of the API, may pause each one: the rest of the
  queue then waits, in place of starting and failing in turn. A stop of the run frees its place. After a
  restart, it has it until it asks or ends.
- **`runs_set_parallel` changes the number while flow runs.** It is kept in `parallel`, in the folder of the runs, until
  the maintainer wants the one of the settings again. A smaller one stops no run, and 0 keeps the queue from going on.
- **flow makes the worktree of a run**, through Orca, on a branch with the name of the run, such as `flow-12`. The
  maintainer can give one of theirs to `runs_start` instead: flow never removes it. Two runs never work in one worktree.
- **It starts from the last state of main**: flow fetches first, as Orca 1.4.310 starts from what the repository knew.
- **It is removed when the maintainer cleans the run**, with `runs_clean`, without force. Until then, a run that ended
  waits for them, with no agent and no place: its pull request may go on, and a run sent to a state after its end goes
  on in its worktree. flow does not guess from git, nor from the forge, whether the maintainer is done with it. One with
  changes in no commit stays, and so does the run: `runs_clean` says why, and is called again once they are in a
  commit. Its branch goes only when it is merged. After `runs_stop`, all stays, until `runs_clean` too.
- **A cleaned run leaves every list**: `runs_join`, `runs_list` and the page. Its folder, with its journal, goes to
  `cleaned/`, in the folder of the runs, where flow does not look for runs. A new run of its issue never takes its name,
  which is the one of its branch: Orca keeps a branch that is not merged. `runs_clean` refuses a run that is not over:
  `runs_stop` comes first. A stopped run keeps the worktree that flow made too: no other run has it until the clean.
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
out of each one, and their guards, as the files are now. flow does not start when that folder has no `index.html`, as
before `cargo quoll build`: it says so before it opens the runs.

- **It reads the routes of `Page`**, a second api of the contract, under `/api`. It lists the group `Workflows`, which
  `Api` lists too, so that a route of the page is a tool of the maintainer as well. The tools stay at `/mcp`, and refuse
  a browser.
- **Its routes are all `GET`**, and a test holds it: flow asks for no password, and a page of any site may send to it.
  It cannot read the answer, which has no CORS header.
- **Its routes answer a `Host` of this machine only**: `localhost`, or an address of loopback. A site whose name was
  made to lead to 127.0.0.1 would be of the same origin as flow, and could read the workflows and the paths that a
  refusal gives. Its `Host` is its own name, and it gets a 403.
- **Its TypeScript is written from the contract**: `cargo quoll gen` prints the OpenAPI document of `Page`, from the
  binary `openapi` of `flow-api`, and orval writes the hooks of TanStack Query from it. Neither is committed.
- **Its stack is Hangar's**: Vite, React with its compiler, TanStack Router and Query, Tailwind and shadcn, Paraglide
  for the words, Vitest with msw, oxlint, ESLint and Prettier. React Flow draws the workflow, on the layout of dagre,
  as mermaid does. [`web.md`](web.md) says how to work on it.

## The let expressions

To CEL, `findings` is a variable like another. `Program::references().variables()` lists the variables of an expression:
flow evaluates those that are a `let` first, then adds them to the context. So:

- a `let` can use another, in any order, and is evaluated only when a guard needs it;
- it has no parameter: it is a value, not a function;
- it must never fail, as it is evaluated before the expression that uses it: a test there, such as `has(p.again) &&`,
  does not protect it. So `p.again` read with no `has` is not a `let`;
- flow refuses, when it reads a workflow, a `let` that uses itself, and a name that is neither a `let` nor one flow
  gives.

When an expression has no value all the same, such as `p.again` read with no `has`, flow takes no transition, and says
which expression and why.

It also compares the keys that an expression reads with the form of the memory and of the points. CEL finds
`report.outcom` only when it evaluates it.

**A key left out must not become `null`**: `has(p.again)` is true for a `null`. A struct whose `again` is an
`Option<String>` gives one, unless the field has `#[serde(skip_serializing_if = "Option::is_none")]`. The raw JSON has the
same trap when an agent writes `"again": null`. So flow reads the report into its type, where such a `null` is a key
left out, and writes that type to the journal, never the agent's JSON.

## The cases

`cases.toml`, next to `workflow.toml`, holds what the tests of `flow-core` check of a workflow. flow itself never reads
it, and no test of the engine reads a workflow of `workflows/`: a change of a workflow changes its folder only.

| Key | What it is |
| --- | --- |
| `stuck` | the task that asks the maintainer what to do when the run goes round. Left out, the workflow has none |
| `most` | the most tasks before the maintainer is told, when each look finds something: 100 when left out |
| `[[case]]` | `state`, `journal`, and `expect`, the `id` of the line that the run takes from that state |
| `[[value]]` | `of`, an expression, `journal`, then `has` and `lacks`, the texts that it gives and those that it does not |
| `[[report]]` | `journal`, `report`, a report that comes after it, and `refused`, every point that breaks a rule of the workflow, in their order: none when it is taken |
| an entry of `journal` | a report, `{ task = "review" }`, with `outcome` (`done` when left out), `head` (1) and `points`; or `{ sent = "Merge" }`, the maintainer sending the run to a state, with `says`, their words; or `{ says = "x" }` alone |
| a point | a point of a kind of the workflow, `{ kind = "finding", id = "F1", severity = "high" }`. A required key left out takes `x`, `[]`, or the first of its values. A point that the kinds refuse makes the case wrong |

```toml
stuck = "stuck"
most  = 10

[[case]]
state   = "Repush"
journal = [{ task = "pr" }, { sent = "Merge" }, { task = "merge", outcome = "nothing_to_do" }, { task = "pr" }]
expect  = "B2"
```

`cargo test -p flow-core --test cases` goes through the cases of each workflow, and gives every one that is wrong, with
its workflow, its number and its state. The simulation then goes through random runs of each workflow, with made-up
reports, whose points it draws from the kinds of the workflow, each checked as a real one, and drawn again when the rules of the workflow refuse it, as an agent mends it:
each prompt is filled, and each run ends, or comes to `stuck` more than 5 times, within `most` tasks when each
look finds something. Now and then, the maintainer sends a run to a state, even one that has ended, and each line of
`next` is taken at least once. Both read `workflows/`, or the folder of `FLOW_WORKFLOWS`, and `FLOW_WORKFLOW` takes one
workflow only.

## A bug that comes back

The question is whether the loop goes round on one problem. The reviewer of `ultra` reads the earlier reviews, so it names
the earlier finding, in `again`. Two bugs of one family rarely look alike: one is in the order of the steps of a
function, the other in what Orca does with a branch, and a reviewer that compares symptoms sees no family. So it writes
the `root` of each `high`, the fix that would have prevented it beyond its line, and compares roots: `again` follows
from that comparison. Two examples:

- the same root: a branch lost when flow stops while it removes a worktree, then a branch that Orca deletes at the next
  restart. Both come from a branch that flow reads from the worktree and from Orca, rather than keeping it itself;
- not the same root: two missing tests, of two behaviours.

A bug that comes back is studied before its next fix (R3): the study fixes its family, rather than the fixes piling up.
The rules of `ultra` hold `again` to an earlier `high`, so that R3 counts right.

## The maintainer

| The run | A message of the maintainer |
| --- | --- |
| has an agent at work | goes to that agent at once |
| waits on an agent's question | is the answer, and goes to that agent |
| is paused, and the agent of its task is still there | goes to that agent, and the run goes on |
| is paused, and that agent has ended, never got its task or has reported it | is refused: restart the task or stop the run |
| is in the queue | is refused: no agent is there |
| has ended | is refused, and flow says so |

The maintainer can also stop a run at any time, or send it to a state: see "A run sent to a state".

No message is ever kept for later, and no guard reads its text: the agent does. All that the maintainer says is in the
journal, and the reviewer gets it, with `{{all.maintainer}}`: else it reports as missing what the maintainer dropped.

### A run sent to a state

`runs_restart` with a `state` of the workflow, and the maintainer's words, has the run go on at that state, with its
journal: to take again a run that ended, at a later step, or to send one back. The run does the task of the state.

- **The journal says it first**, with an entry that has `state`: a guard reads in `last.maintainer` that the run was
  sent there. The run
  does not act on the report of the task that it leaves.
- **The agent of the task gets the words**, after its prompt, whatever the workflow: flow adds them to each prompt of the
  task until it is over, as when its agent is started again. When flow stops
  between that entry and the run at its state, it puts the run there at its next start: paused, as its agent may have
  been stopped, in the queue after its end, or ended at a state that ends the run.
- **A run at work, asking or paused has its agent stopped first**, as `runs_stop` does: when one cannot be stopped, the
  run is paused at its state, and nothing is written. An agent that keeps its conversation stays, as when the run leaves a
  state, unless it was on the task with no report: its next task is then a new conversation.
- **A run that ended goes back to the queue**, at the place that it had in its order: before the runs put there after
  it, so a merge sent in the morning does not wait for the work of the day. It works once it has a place. flow reads its
  workflow again, as for any run put in the queue, and the run goes on in the worktree that stayed, so in its pull
  request. A worktree of the maintainer was never removed: the run takes it back, unless another run has it now.
- **A worktree that is gone, as removed by hand, is not made again**, as it would not have the work of the run. flow
  forgets one that it made for a run that ended, which then does not go on. At the start of a task, it pauses the run.
- **A run in the queue stays there**, at its new state. A stopped run does not go on.
- **A prompt may be filled before the first report**, when the run is sent to its state then: `previous` is then
  empty, with no task, no outcome and no point. Nor is `previous` always the one that a state expects, after another
  task: the study and the issues of `ultra` read the last review, with what was fixed since, in `open_back` and
  `open_highs`.
- **Words with no state are refused**: `runs_say` gives them to the agent. With no state, `runs_restart` starts the task
  of a paused run again, as in "An agent that stops".

### A question of an agent

The agent that knows the case asks, when its prompt or its task needs it:

| The case | Who asks |
| --- | --- |
| a task cannot go on | the agent of the task |
| three fixes of the pull request were not enough (P3) | a new agent, in the task `stuck`: it has the reports, says what does not work, and gives options |
| the merge | nobody: a run of `fast` or `ultra` ends at a green pull request, and the maintainer sends it to `Merge` with `runs_restart` |
| before the merge | the agent of the forge, when the prompt of `merge` says to ask. A change that the maintainer wants is a `finding` of its report |
| the merge is blocked, or the pull request moved again after several tries | the agent of the forge, in its task `merge` |

When the issue is already done, `code` reports `nothing_to_do`, and the run ends with no question (D2).

**The prompt of `stuck` must always ask**: it is what keeps the loop from going round with nobody told. Whether a run
merges is the choice of each workflow: in `fast` and `ultra`, a pull request that is ready ends the run, and waits for
the maintainer without holding a place in the queue. When the pull request moved before its merge (M2), the run goes to
`Repush`, which pushes it again and goes back to `Merge` once it is ready (B2). A finding there sends it to `Fix` (B1),
and the run then ends at `PR`, for the maintainer to look at it again. The prompt of `merge` gives their words at each
try, as flow adds them to the first only. Whether `merge` asks again is the choice of its prompt.

**The prompt of `merge` must say when to ask**: `nothing_to_do` is only for a pull request that moved, and M2 then looks
at it again. No guard counts these turns, so a merge blocked by anything else, such as a protection of the branch, would
go round with nobody told. The prompt gives the agent the earlier reports of `merge`, for it to see that it is not the
first try.

**The pull request holds what the maintainer reads before the merge**: what changes, what the reviews found, what was
fixed, and what is left open, as the prompt of `pr` says. The maintainer decides on it, then sends the run to `Merge`:
the prompt of `merge` gives the agent only the earlier tries of the merge.

A question ends the agent's turn, not its task:

1. The agent gives a `needs_decision` report with its questions, and stops.
2. flow asks the maintainer. The run stays in its state, and no guard is read.
3. The answer goes to the same agent, in the same conversation: it has kept its context.
4. The agent goes on with its task, and can ask again. Its `done` report is the one that the guards read.

So an agent stays open until its task is finished, even one that is new for each task, such as the reviewer.

### An agent that stops

An agent can end with no report that a guard reads: it crashed, its terminal was closed, the API cut it, such as at a
limit, or its report is `failed`. flow then pauses the run and tells the maintainer why, with the last report. It is a
fact, not a question: flow starts nothing on its own. The maintainer either:

- **speaks to the agent**, when it is still there;
- **restarts the task**: the same prompt, filled again, to a new conversation of the agent. The run is still in its state;
- **stops the run**: its branch, its worktree and its pull request stay as they are.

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

The agent of a paused run may still be there: after a limit of the API, `runs_say` goes on with it, in the same
conversation. When a command that it had started wakes it, its report is taken as if the run were not paused.

The journal keeps a `failed` report, but the memory does not have it: a task that failed counts for nothing in a guard.
