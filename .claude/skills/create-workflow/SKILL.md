---
name: create-workflow
description: Create or change a workflow of flow, the loop of agents written in `workflows/<name>/workflow.toml` with its prompts. Use when the user wants a new workflow, a new loop of agents, another state, guard, agent or prompt in one, or asks why a workflow goes round or stops.
---

# Create a workflow

A workflow can be for any work that agents do in a git worktree, not only for code. Its shape comes from that work: take the
form of the workflows that exist, never their states by habit.

## 1. Read the format

Read `docs/workflow-format.md`, at least "The file", "The memory", "The report", "The prompts" and "The let expressions".
It is the reference, and this skill does not repeat it. Then read the example of "Write a workflow" in `README.md`, and
`workflows/shared/rules.md`. The workflows of `workflows/` show the form of the files: take none of their states,
tasks, kinds of points or rules by habit.

## 2. Know the work

Find these in the request. Ask the user, in one go, only for what it does not say and you cannot decide:

- what a run takes as its `brief`, an issue, an instruction or both, and what it leaves when it ends;
- what can be wrong with the work, who sees it, and what is then done again;
- how many times, and what happens after the last one;
- what the user decides on their own;
- what an agent may do for real: install, publish, pay, write to somebody.

## 3. Draw the loop

Show the user the states and the transitions, in a few lines or a diagram, before you write the files. Keep the fewest
states that do the work:

- A state is a task whose report decides what comes next. Two tasks in a row with nothing to decide are often one.
- Who checks a work is not who did it: a `stateless` agent has a new conversation for each task.
- A question to the user needs no state: the prompt of a task says to ask, and the same agent acts on the answer. When the
  answer can send the work back, that agent reports it as a fact that a guard reads, such as a `finding`.
- A task that an agent calls on when it sees fit, such as advice or a check before it builds more, needs no state
  either: `asks = { check = 2 }` on the task that asks, and `about`, what it is for, on the task asked. flow tells
  the agent after its prompt whom it may ask, what for, and how many times are left: its prompt does not say it. The
  agent reports `needs_answer`, and the answer is in `last.check`, and no step of the run. Take a state when the task
  must always come, as a check before the end: a guard sends the run there when `last.check` did not read the last
  commit.

## 4. Write it

In `workflow.toml`:

- **`description` says what the workflow is for**, and when to take it rather than another: a session that knows nothing else
  chooses by it.
- **Each loop has a limit**, counted in the memory, such as `size(all.check) >= 3`. Its guard comes before the one that goes round, as the first line that
  holds is taken. After the limit, the run goes on with what is left, or comes to a task that always asks the user what to
  do. Name it in `stuck`, in `cases.toml`: the simulation answers it as the user would. With no loop, there is none.
- **The count of a limit starts again when the user decided**: they answered the task that asks them, else the run is
  back there at once, or they sent the run to a state, else a run sent back after its end stops at its first turn.
  `told = "latest(last.stuck, all.maintainer.filter(m, has(m.state)))"` and `size(all.check.since(told)) > 3`, for a
  task `stuck`. A count of what happened, as whether there is an earlier check to compare with, reads all. The
  simulation does not see it: write a case for each.
- **The user can send a run to any state**, with their words, even after its end: a state that no line reaches is valid.
  The journal has an entry with `state` for it, and flow tells the agent of that task, with their words. No report led
  the run there, so `previous` is empty until that task reports: `previous` says how the run came to the state, and
  `last.<task>` what a task found.
- **A `let` names a fact, never a role**: "what the last check left", not "what the fix works on". After a send, the
  run need not be right, only safe: it ends or comes to the task that asks the user, and each value that a prompt gives
  is what the prompt says it is. The user's words say what to do with it.
- **A guard reads the memory that flow keeps**: `report`, `previous`, `last.<task>`, `all.<task>` and
  `last.maintainer`. "Since" compares the `n` of reports, `last.maintainer.n > last.check.n`, and
  `all.write.since(last.check)` gives those of a list that came after one. `latest(last.check, last.write)` is the one
  that came last, and `all.check.points('finding')` the points of every report of a list, `all.check.points()` all of
  them: write no loop in a loop for them, and never `all.check.points`, which flow refuses. A workflow writes no
  memory: when a rule needs one, write the rule another way, such as a state of its own.
- **A guard reads facts of a report**: its `outcome`, the `kind` of its points, and a key whose values are declared, as
  `high | low`. Never the words of a text. The prompt tells the agent which fact to give in which case.
- **`[points]` declares each kind of point** that a guard or a prompt reads, with its keys: `text`, `id`, `texts`,
  `ref <kind>`, `refs <kind>` or the values, as `high | low`, with `?` when it can be left out, then what it means. A
  guard names a point by a key of the form `id`, one at most in a kind and never with `?`: flow gives it to a new
  point, which leaves it out, as `F8`, and an agent gives it only for a point of that kind already reported in a
  report `done` or `nothing_to_do`. A key `ref <kind>` names one such point by its id, `refs <kind>` several: flow
  checks that each name exists, never that two points are the same thing, which is a task's to judge.
  `r.points('finding')` gives the points of a kind, and `r.points('finding', 'reply')` those of both, in the order of
  the report: give each kind its own call only when the prompt gives each a title of its own. The agent reads them as
  they are written: say what it would get wrong. flow refuses any other kind, key or value. `question` is flow's own.
- **A rule of a point that a guard counts on goes under `[points.<kind>.check]`**: a CEL expression on `point` that must
  hold, and its key tells the agent what it broke. flow refuses the report with it, for the agent to mend it. It reads
  the memory before the report that comes, which is `report`.
- **A `let` must have a value each time it is used**, with no key read without `has` when it can be left out.
- **A pull request can need no agent**: `publish = { forge = "prompts/publish.md" }`, whose first line is the title. Its
  report is `done` once merged, or `failed` when it is red: a guard on `report.outcome == 'failed'` sends the run to the
  task that mends it, whose prompt reads `last.publish.summary`. That loop needs a limit too. flow reads no comment
  there.

In the prompts:

- **An agent knows only its prompt**, the files of its `system` and its worktree. What another one found goes in with
  `{{ }}`. One that is not `stateless` can lose its conversation: its prompt gives the last report of its task when
  `run.stateless`, such as `{{ run.stateless ? last.write : [] }}`.
- **A run on a subject that had others gets their names in `run.earlier`**, oldest first, the cleaned ones too, as
  `task_journal` takes them with `run`. flow only gives the names: the prompt of the task that starts the work says
  what to read there, such as what an earlier run did or left open.
- **Keep the prompt short: it has 120 KiB at most.** Give the last report of a task, and the points still open. Never
  give every report of the run, nor every point: the prompt would grow at each step. The agent reads the rest in the
  journal, with the tool `task_journal`, which the prompt names.
  - Good: `all.check.since(last.write).points('finding')`, what was found since the last write.
  - Bad: `all.check.points('finding')`, what was found since the start.
- **Write only what the agent would get wrong without it**: the goal, what it needs, and which points to report. Not the
  form of a report, nor the rules of the repository: it has both.
- **Say when to give each value of a key that a guard reads**, as `high` or `low`. The agent only has what `[points]`
  says of it.
- **An agent that can find again what an earlier one found** gets the earlier reports, and is told what makes two
  findings the same one. When telling it takes a model, it is a task of its own, whose outcome a guard reads. The rules
  of the kind refuse a report that breaks what the guards count on.
- **Say where the result goes.** At the end, flow keeps the worktree until the user cleans the run with `runs_clean`,
  then removes it, and the branch stays on this machine: a task must commit and push, or publish, what the run is for. With nothing to
  keep, the worktree stays clean, else flow leaves it.
- **A task can be started again**, after a pause: before it publishes, it looks at what is there already. The user is asked
  before what cannot be undone.
- At the end, the user is sent the `summary` of the last report, and nothing else: say what it must hold.
- End with `Questions: in {{run.language}}.`, as `rules.md` counts on it.

Give each agent `../shared/rules.md`, and write the prompts of the workflow in its own folder. A prompt of
`workflows/shared/prompts/` is of the workflows that share it, with the tasks and the `let` that it reads: do not change
one for another workflow.

## 5. Test it

Write `cases.toml` next to `workflow.toml`: its form is in "The cases" of `docs/workflow-format.md`, with an example.

- **A case for each line of `next`**, with the shortest journal that takes it: `{ task = "check", points = [{ kind = "finding", id = "F1" }] }`
  is a report, `{ sent = "Check" }` the user sending the run to a state, `{ says = "x" }` their words.
- **A case at each limit**: the last turn that goes round, and the first that stops, such as 3 checks and 4. And one
  where the count starts again, after `stuck` and after the user sent the run to a state.
- **A `[[report]]` for each rule**: a report that breaks it, with the texts `refused`, and one that keeps it, with none.
- **A `[[value]]` for a `let` that a prompt gives**, such as what is left to fix: `has` what it must give, `lacks` what
  it must not.
- **A case for each guard that reads an answer**: `{ task = "check", head = 2, answers = "writer" }` is the report of a
  task asked by the agent `writer`, which goes in `last.check` and no step of the run.
- **`stuck` and `most`**: the task that asks the user, and the most tasks before they are told when each check finds
  something. Count `most` from the guards, on the longest way, and say how in a comment. Each answer counts: a task
  with `asks = { check = 2 }` that comes 3 times on that way adds 6.

```bash
flow test <folder>
FLOW_WORKFLOW=<name> cargo test -p flow-core --test cases
FLOW_WORKFLOW=<name> cargo test --release -p flow-core --test simulation -- --nocapture
```

`flow test`, the program of a release or of a build, does both for the workflow of one folder; with the sources, the two
tests do the same. The cases come first: each wrong one is given, with its number and its state. The simulation reads
the files as flow does, then goes through random runs, which the user sends to a random state now and then. Before each
report of a task with `asks`, its agent asks those tasks, and flow must refuse one question more than `asks` allows.
Each run must end or come to `stuck`, within `most` tasks when each check finds something. With `--runs` or `FLOW_RUNS`,
each transition must be taken too: the 40 runs of the default may miss one that only a long way takes. It prints the
most tasks done with the user told nothing, and the lines never taken: see that it is what you meant. `--runs 300` or
`FLOW_RUNS=300` goes through more runs, and `--seed <seed>` or `FLOW_SEED=<seed>` takes again the one that a failure
names. `FLOW_WORKFLOWS=<folder>` reads the workflows of another folder than `workflows/`. Mend the workflow or its
cases, never `flow-test` nor a test of `flow-core`: no test of the engine reads a workflow of `workflows/`.

Its reports are made up and it does not read what the prompts say, so go through one run by hand, from the first task to
the end. For each task: does its prompt give all that it needs, and ask for each fact that the guards of its state read?

Add the workflow to the README, which says what each one does. Then tell the user what the simulation gave, and that no real
agent has tried the workflow yet.
