# The runs

How flow takes a run through a workflow, which [`workflow-format.md`](workflow-format.md) says how to write.

## The run

A run takes one piece of work through a workflow, in a worktree for it alone. Who starts the run gives it two texts,
and a third one if they want:

- **its subject, a short name**: one line of 40 characters at most, such as `#12` or `fix-login`. The name of the run,
  of its folder and of its branch come from it, such as `flow-12`, and the news show it. A longer one is refused: what
  to do is in the brief.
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
- **Each conversation has an id**, which flow gives, and under which Claude keeps it on the disk. `run.json` keeps the
  id of each agent that keeps its conversation, after the end of its process too.
- **A report is kept, then acted on**, in two steps: the agent does not wait for what comes next.
- **A `stateless` agent is stopped when its task is done.** One that is not gets its next task as a message. When its
  process has ended, a new one goes on with its conversation, with `claude --resume` and the options of the first: what
  waits for the agent is its first message, its next task, an answer or the maintainer's words. No agent runs twice: the
  new process starts only once the last one has ended.
- **A conversation that cannot be resumed starts anew**, such as one whose file Claude no longer has: the runner says
  that the agent did not start, and flow starts a new conversation, with a new id, whose first prompt is the one of the
  task, filled with `run.stateless` true, then what waited for the agent. Once it has started, the journal says so, with
  an entry `why`, before the words or the report that follow, and `run.json` keeps the new id. Only then: when the
  runner cannot tell whether the agent started, the run is paused, as for any start, and when the new one does not start
  either, the next try goes on with the old conversation.
- **What fails between two tasks pauses the run**, as an agent that stops does: an agent that does not start, or cannot
  be stopped, a guard with no value. When the task was done, a restart goes on from its report, and does not do it
  again.
- **After a stop, flow opens the run again**: it acts on a report that it had no time to act on, then looks whether the
  agent is still there, and asks one at rest for its report. When flow stopped while it started an agent, for a task, an
  answer or the maintainer's words, the run is paused, as that agent may be there with flow not knowing it: it never
  starts a second one on its own. That pause is written in `run.json` alone while the start, or the answer to an agent
  that is still there, is under way: the list and the view of the run keep its status until it ends. So it is when the
  start fails: the run waits for a restart, and refuses words until then.
- **`run.json` keeps the start under way**, with the name of its conversation, until the runner says how it went. Before
  any new start, and before it stops the agents of the run, flow has the runner find the agent that a start cut by a
  stop of flow, or that gave no answer, left running, and stops it: it never takes it on. When the runner cannot say,
  nothing starts, and the run stays paused.

## The queue

- **`runs_start` puts a run in the queue**, so the maintainer can give many at once. The first one starts as soon as
  there is a place: the oldest, unless the user gave an order, as "The tickets" says. Its worktree is made only then, so
  it starts from a main that has the merges before it.
- **A run that asks leaves its place**, else a question at night would stop the queue. With its answer it goes on at
  once, even over the number: the maintainer does not wait.
- **A run whose pull request flow waits for takes no place**, `waiting` as well as `ready`. After the report of that
  task, it goes back to the queue, in its order, before an agent does its next one. When the user sends it to a state,
  it goes on at once, even over the number.
- **A run that is paused keeps its place.** What paused it, such as a limit of the API, may pause each one: the rest of
  the queue then waits, in place of starting and failing in turn. A stop of the run frees its place. After a restart, it
  has it until it asks or ends.
- **`runs_set_parallel` changes the number while flow runs.** It is kept in `parallel`, in the folder of the runs, until
  the maintainer wants the one of the settings again. A smaller one stops no run, and 0 keeps the queue from going on.

## The tickets

**A ticket is a run that is not started yet.** It has its name, its folder and its journal from the first day, so what
names a run names a ticket: when it starts, nothing is copied, and its name stays. `runs_tickets` gives them all, in the
order in which they start, those of the queue too.

- **A new ticket is to sort**: flow does not start it until the user lets it, with `to_sort: false`, so a session can
  write down many with no agent at work on them. A run given to `runs_start` is a ticket that may start at once, until
  it does.
- **A ticket is in the queue once it is no longer to sort, waits for nothing, and its workflow reads.** Until then,
  `runs_list` and `runs_show` do not give it, as they give what goes on: `runs_show` says that `runs_tickets` does.
- **`after` names the runs whose work must be merged before it starts**, started or not, or cleaned. `waits_for` gives
  those that are not merged yet. A ticket that would wait for itself, through others or not, is refused, as it would
  never start, and so is a name that flow does not know.
- **The user says that a run is merged, with `runs_merged`**: flow guesses it neither from git nor from the forge. The
  run is over, cleaned or not, and named as the tickets have it in `after`, by the name that it had in the list. It
  gives the tickets that go in the queue by it. An end, a stop or a clean releases nothing: the work may be in no merge,
  and what comes after it would start from a main without it.
- **A merged run that goes on after its end is merged no more**, as its new work is not: each ticket not started that
  comes after it waits again. It is also the way back from a merge said by mistake, for a run that ended. A new
  run that takes the name of an old one is not merged either.
- **The oldest starts first until the user moves a ticket**, with `place`: before another one, or last. flow then keeps
  the order, a new ticket goes last, and a run that goes back to the queue, after its end or after its pull request, has
  the place that it had.
- **A change comes before the start of the ticket, or after it**: the run starts with all of the change, or the change
  is refused, as the run is started, and nothing changes. It never starts with a part of it.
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

## The worktree of a run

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
agent: see [A question to another task](workflow-format.md#a-question-to-another-task). An entry `why` says that the
conversation of the agent `from` was lost, and a new one began: `why` is what the runner said, see "The run". The memory
does not have it.

No expression reads it: flow rebuilds from it the memory of the run, which they read.

An agent reads the journal of its run with `task_journal`, in parts, as the maintainer does with `runs_journal`, and the
journal of another run too: see [The tools](server.md#the-tools-and-the-routes).

`runs_journal` gives it as it is, of a run under way, ended, or of `cleaned/`, in the same parts as `task_journal`.
With `points`, a list of kinds of points such as `["question", "finding"]`, it gives only the reports that hold a point
of one of these kinds, in order, each once, with its points of those kinds only, in their own order: the messages are
left out. An empty list is no filter, as when `points` is left out.

What flow needs to go on after a stop, such as the task under way and its terminal, is kept apart: no guard sees it.

## The pull request of a run

A task with `forge` has flow open the pull request, with no agent: [The pull request, with no
agent](workflow-format.md#the-pull-request-with-no-agent) says how a workflow asks for it.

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
its token, under `[forges]`: see [The tools](server.md#the-tools-and-the-routes). flow pushes with the credentials that
git has, not with that token.

## What the maintainer is told

- **The maintainer is told in the last session that called `runs_join`**: a question, a pause, a pull request that is
  ready, the end of a run. What waits already is told as it joins, a run that ended too, until they clean it. With no
  session, flow goes on and nobody is told.
- **It is the mail of Orca, sent by the session to itself**, as a mail needs a terminal that sends it. It waits while
  the maintainer types. A text typed in their terminal would be sent with what they have begun to write: tried in Orca
  1.4.310.
- **The news go through the trait `Channel`**, and `OrcaMail` is the one channel.
- **flow does not start when a run that is not over cannot be opened**, such as after a mistake in its workflow: its
  agent may still be at work, and nobody could stop it. A ticket whose workflow is wrong does not keep it from starting,
  as it has no agent: see "The tickets".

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
  run is paused at its state, and nothing is written. An agent that keeps its conversation stays, as when the run leaves
  a state, unless it was on the task with no report: its process is then stopped, and a new one goes on with its
  conversation.
- **A run that ended goes back to the queue**, at the place that it had in its order: before the runs put there after
  it, so a run sent back in the morning does not wait for the work of the day. It works once it has a place. flow reads
  its workflow again, as for any run put in the queue. Its work counts as merged no more, and the run goes on in the
  worktree that stayed, so in its pull request. A worktree of the maintainer was never removed: the run takes it back,
  unless another run has it now.
- **A worktree that is gone, as removed by hand, is not made again**, as it would not have the work of the run. flow
  forgets one that it made for a run that ended, which then does not go on. At the start of a task, it pauses the run.
- **A run in the queue stays there**, at its new state. A stopped run does not go on.
- **Words with no state are refused**: `runs_say` gives them to the agent. With no state, `runs_restart` starts the task
  of a paused run again, as in "An agent that stops".

What a guard and a prompt read then is in [A run that the maintainer sends to a
state](workflow-format.md#a-run-that-the-maintainer-sends-to-a-state).

### A question of an agent

The agent that knows the case asks, when its prompt or its task needs it: a task that cannot go on, or a choice that
is the maintainer's. flow has no state for a question, and asks none itself.

**When a run ends, the maintainer is sent the `summary` of its last report**: the prompt of the last task says what
they must find there. The run then waits for them, with no agent and no place in the queue: a change that they want
then is the run sent to a state, with their words.

A question ends the agent's turn, not its task:

1. The agent gives a `needs_decision` report with its questions, and stops.
2. flow asks the maintainer. The run stays in its state, and no guard is read.
3. The answer goes to the same agent, in the same conversation: it has kept its context.
4. The agent goes on with its task, and can ask again. Its `done` report is the one that the guards read.

So an agent stays open until its task is finished, even one that is new for each task.

### A task that answers another one

A workflow says which task may ask which: see [A question to another
task](workflow-format.md#a-question-to-another-task). While a task answers:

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

An agent can also forget its report: it ends its turn, and its terminal stays open. flow asks it for the report, twice
for one task, then pauses the run with its last words. It asks for nothing:

- while a command or a subagent of the agent still runs, such as a wait for the CI, as its end wakes the agent. One that
  never ends, such as a server, hides an agent that forgot;
- while a turn that the agent planned is to come;
- at the end of the turn where the agent gave a report.

**A turn may also end while flow is stopped**, and nothing tells it later. So when flow opens a run again, whose agent
has a task with no report, it looks whether that agent is at rest, and then asks it for the report. This is the first of
the two times, and the end of the next turn goes on from there.

- **The look alone never pauses the run**, however many times flow starts again: an agent at rest may wait for a
  command, which only the end of its turn tells for sure.
- **One at work, one that asked the maintainer, and one whose run is paused are told nothing.**
- **An agent at work is looked at once more, a minute later**, unless flow hears of it before: Orca may not know yet
  that its turn has just ended. When Orca cannot say, or does not list the agent, flow looks again each minute.
- **A turn that ends during the look counts once**: the message answers it. One that the API cut pauses the run, as at
  any other time.

**flow writes to an agent that gave a report once that turn is over**, the next task as well as an answer, and waits 20
s for it at most. Claude reads a message in the turn under way or in the next one, and no hook tells which: tried, with
`UserPromptSubmit` too. Asked for the report of a task that it had not read yet, a real Claude knew of no such task. The
run is busy meanwhile, but what reads it does not wait: the list of the runs, the view of one and its journal are kept
beside it, as the run last changed.

The agent of a paused run may still be there: after a limit of the API, `runs_say` goes on with it, in the same
conversation. When a command that it had started wakes it, its report is taken as if the run were not paused.

The journal keeps the `failed` report of an agent, but the memory does not have it: a task that failed counts for
nothing in a guard.
