---
name: create-workflow
description: Create or change a workflow of flow, the loop of agents written in `workflows/<name>/workflow.toml` with its prompts. Use when the user wants a new workflow, a new loop of agents, another state, guard, agent or prompt in one, or asks why a workflow goes round or stops.
---

# Create a workflow

A workflow can be for any work that agents do in a git worktree, not only for code. Its shape comes from that work: take the
form of the workflows that exist, never their states by habit.

## 1. Read the format

Read `docs/workflow-format.md`, at least "The file", "The journal", "The report", "The prompts" and "The let expressions".
It is the reference, and this skill does not repeat it. Then read one workflow of `workflows/`, with its prompts, and
`workflows/shared/rules.md`.

## 2. Know the work

Find these in the request. Ask the user, in one go, only for what it does not say and you cannot decide:

- what a run takes as its `subject`, the number of an issue or a short text, and what it leaves when it ends;
- what can be wrong with the work, who sees it, and what is then done again;
- how many times, and what happens after the last one;
- what the user decides on their own;
- what an agent may do for real: install, publish, pay, write to somebody.

## 3. Draw the loop

Show the user the states and the transitions, in a few lines or a diagram, before you write the files. Keep the fewest
states that do the work:

- A state is a task whose report decides what comes next. Two tasks in a row with nothing to decide are often one.
- Who checks a work is not who did it: an agent without `keep` has a new conversation for each task.
- A question to the user needs no state: the prompt of a task says to ask, and the same agent acts on the answer. When the
  answer can send the work back, that agent reports it as a fact that a guard reads, such as a `finding`.
- When the user looks at the work before it goes on, such as a pull request before its merge, the run comes to a state
  with `wait = true`, and no `do` nor `next`: it waits for them, with no agent and no place in the queue, until they send
  it to a state. Its comment says which states they may send it to, and why.

## 4. Write it

In `workflow.toml`:

- **`description` says what the workflow is for**, and when to take it rather than another: a session that knows nothing else
  chooses by it.
- **Each loop has a limit**, counted in the reports. Its guard comes before the one that goes round, as the first line that
  holds is taken. After the limit, the run goes on with what is left, or comes to a task that always asks the user what to
  do. Call it `stuck`: the simulation knows it by this name. With no loop, there is no `stuck`.
- **The count starts again after `stuck`**, else the run is back there at once. The simulation does not see it.
- **The user can send a run to any state**, with their words, even after its end: a state that no line reaches is valid.
  The journal has an entry with `state` for it, and flow adds their words to the prompt of that task. It may come before
  the first report, where `report` is empty, or after any task: a `let` that needs the report of a given task looks for
  it in `reports`.
- **A guard reads facts of a report**: its `outcome`, the `kind` and the `severity` of its points. Never the words of a
  text. The prompt tells the agent which fact to give in which case.
- **A `let` must have a value each time it is used**, with no item taken from an empty list:
  `size(looks) == 0 ? [] : looks[size(looks) - 1].points`.

In the prompts:

- **An agent knows only its prompt**, the files of its `system` and its worktree. What another one found goes in with
  `{{ }}`. One that has `keep` can lose its conversation, so its prompt stands on its own too.
- **Write only what the agent would get wrong without it**: the goal, what it needs, and which points to report. Not the
  form of a report, nor the rules of the repository: it has both.
- **Say what `high` and `low` mean here.** The agent only knows that a `high` must be fixed before the merge.
- **An agent that can find again what an earlier one found** gets the earlier findings, and is told to write the `root`
  of each `high` and to compare roots, then to name the earlier `high` of the same root in `again`. flow refuses a `high`
  with the `id` of an earlier one and no `again`.
- **Say where the result goes.** At the end, flow keeps the worktree while its branch is on the forge, else removes it,
  and the branch stays on this machine: a task must commit and push, or publish, what the run is for. With nothing to
  keep, the worktree stays clean, else flow leaves it.
- **A task can be started again**, after a pause: before it publishes, it looks at what is there already. The user is asked
  before what cannot be undone.
- At the end, the user is sent the `summary` of the last report, and nothing else: say what it must hold.
- End with `Questions: in {{run.language}}.`, as `rules.md` counts on it.

Give each agent `../shared/rules.md`. Take a prompt of `workflows/shared/prompts/` only when it fits as it is: they are for
an issue that ends in a pull request, need some names in `[let]`, and some read the reports of tasks by name, such as
`code`. Else write your own, and do not change a shared one for one workflow.

## 5. Test it

```bash
FLOW_WORKFLOW=<name> cargo test --release -p flow-core --test simulation -- --nocapture
```

It reads the files as flow does, then goes through random runs, which the user sends to a random state now and then. Each
one must end or come to `stuck`, within 100 tasks, and each transition must be taken. It prints the most tasks done with the user told nothing: see that it is what you meant.
`FLOW_RUNS=200` goes through more runs, and `FLOW_SEED=<seed>` takes again the one that a failure names. Mend the workflow,
not the test, and change no other test of `flow-core` for it: flow does not depend on a workflow.

Its reports are made up and it does not read what the prompts say, so go through one run by hand, from the first task to
the end. For each task: does its prompt give all that it needs, and ask for each fact that the guards of its state read?

Add the workflow to the README, which says what each one does. Then tell the user what the simulation gave, and that no real
agent has tried the workflow yet.
