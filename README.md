# flow

flow takes issues, or your instructions, to a green pull request with a team of coding agents: one codes, another one
reviews, a third one takes care of the pull request. You give the work, answer the questions, and merge the pull
requests.

What the agents do, and in which order, is in a TOML file. A new workflow is a new folder, with no Rust to write.

## Start it

You need Orca and Claude Code. For each repository:

- add it to Orca, which makes the worktrees;
- open it once in Claude Code, and say that you trust it. Else its agents do not start: skipping the permissions, as flow
  does, does not skip this question;
- have the program of its forge logged in, such as `gh` for GitHub: the agents open the pull requests with it.

1. Get it. The last commit of `main` whose checks pass is the prerelease
   [`edge`](https://github.com/4thlabs/flow/releases/tag/edge), for macOS on Apple silicon and for Linux on x86_64:

   ```bash
   # macOS
   curl -fsSL https://github.com/4thlabs/flow/releases/download/edge/flow-aarch64-apple-darwin.tar.gz | tar xz
   # Linux
   curl -fsSL https://github.com/4thlabs/flow/releases/download/edge/flow-x86_64-unknown-linux-musl.tar.gz | tar xz
   ```

   Its folder, `flow`, holds the program, its page and the workflows of `workflows/`. Or [build it](#build-it).
2. Write its settings, `flow/flow.toml`:

   ```toml
   listen    = "127.0.0.1:4170"
   workflows = "workflows"  # a relative path starts from the folder of this file
   runs      = "runs"       # where the runs are kept
   parallel  = 2            # how many runs work at once
   language  = "English"    # the one of the questions
   orca      = "orca"       # the program of Orca
   page      = "page"       # the page it serves: leave it out for none
   token_hash = "…"         # the line that `flow/flow token` prints
   theme     = "theme.toml" # the colours of the UI, as docs/ui.md says: leave it out for flow's

   [forges."github.com"]    # only for a workflow whose pull requests flow opens itself: leave it out for none
   token_env = "GITHUB_TOKEN"
   ```

   `token_env` names the variable that holds the token of GitHub, in the environment where you start flow: never write
   the token itself here. Make a classic token, with the scope `repo`: the permissions of a fine-grained one have none
   for the checks. flow pushes with the credentials of git, not with it. No workflow of `workflows/` needs this.

3. Make the token of flow: `flow/flow token` prints it, with the line `token_hash = "…"` to put at the root of the
   settings, which keep only its hash.
4. Start it: `flow/flow serve flow/flow.toml`.
5. Tell Claude Code, once, with that token:

   ```bash
   claude mcp add --scope user --transport http flow http://127.0.0.1:4170/mcp --header "Authorization: Bearer <token>"
   ```

   The tools of the runs take it. With no token, or another one, a tool says what to do. An update from a flow that
   took none needs both: the line in the settings, and the header in the MCP settings of the session, which
   `claude mcp remove flow` then `claude mcp add` give.

To update it, stop it with Ctrl-C, get it again in the same place, and start it: its settings and its runs stay, and it
finds its runs again. One flow at a time has a folder of runs: a second one on the same runs stops, and says that
another flow has them. A run reads its whole workflow when you put it in the queue, and again each time flow starts. A
ticket, a run not started yet, reads it when you write it and when you let it start too. flow
does not start when a run that has started and is not over no longer fits its workflow, such as one whose state is gone.
A ticket in this case stays, does not start, and says why.

flow names the conversation of each agent in its settings, and takes a report only from the conversation that has the
run. An agent started by a flow from before this naming cannot report to a later one: let the runs under way end, or
stop them, before such an update.

> [!WARNING]
> The agents ask for no permission: they can run any command that you can. Their tools take no token, so flow listens on
> your machine only.

### Build it

You need the latest stable Rust, and for its page, which draws the workflows, Node 24, as [its notes](docs/web.md) say.

1. Build the program: `cargo build --release -p flow-server`.
2. Build its page, in `web/`: `npm ci`, then `cargo run --locked -p flow-api --bin openapi > openapi.json`,
   `npx --no orval` and `npm run build`, which write it in `web/dist`.
3. Write its settings, `flow.toml`, at the root of the repository, as above, with `page = "web/dist"`.
4. Start it: `target/release/flow serve flow.toml`.

To update it, pull `main`, build it again, stop it with Ctrl-C, and start it: what is said above of the runs under way
holds here too.

The program has four commands, which `flow --help` lists: `flow serve <settings>` serves the runs, `flow test <folder>`
tests a workflow, `flow token` makes the token, and `flow window` opens the UI in a window.

### Try its three modes

- **The server**: `flow serve flow.toml` serves the runs, their tools and, with `page`, the page, at the address of
  `listen`. It runs on a machine with no display.
- **The window, on its own flow**: `flow window flow.toml` opens the UI in a window, and serves the runs as
  `flow serve` does, to the agents and their tools too, until the window is closed, or Ctrl-C or `SIGTERM` comes,
  which close it too. Then flow stops, and the agents go on without it. The window has a token of its own, made at each start: it asks for none.
- **The window, on another flow**: `flow window --server http://127.0.0.1:4170` opens the UI on a flow that runs
  elsewhere, with its token, from the file of `--token-file`, or else from the variable `FLOW_TOKEN`: never on the
  command line. Its runs, their lock and their addresses are that flow's. A wrong token, or a flow that does not
  answer, is said in the window, which calls again until it does.

The window is in a build with the feature `window`, `cargo build --release -p flow-server --features window`, which
needs GTK 4 on Linux, `libgtk-4-dev` on Debian or Ubuntu. A build without it, as the binaries of `edge`, says so, and
how to build it, before it starts anything.

A second flow on the same runs, a `serve` or a window, stops before it opens them, and says that another flow has them:

```text
Error: another flow has the runs of /home/you/flow/runs: stop it first
```

## Use it

Open a Claude Code session in Orca, and talk to it:

- "Join flow": the questions come to this session from now on.
- "Which workflows are there?"
- "Run the issues 12, 13 and 14 of 4thlabs/flow with `fast`."
- "In 4thlabs/flow, with `fast`: the login keeps the user signed in for a day, not an hour."
- "Issue 4thlabs/api#12 takes 4thlabs/api and 4thlabs/client: run both with `ultra`."
- "Where are the runs?"
- "Run 4 at once."
- "Send flow-12 back to `Review`: the fix missed the point."
- "Put the issues 12, 13 and 14 on the board, 14 after 12."
- "Let 13 start, before the others."
- "flow-12 is merged."

It calls these tools:

| Tool | What it does |
| --- | --- |
| `runs_join` | has flow write to this session when a run asks, is paused, has a pull request ready to be merged, or ends. A run that ended waits for you until you clean it |
| `workflows_list` | says what each workflow is for |
| `workflows_show` | gives a workflow, with its states and their guards, its tasks with what each may ask, and its agents |
| `runs_start` | puts a run in the queue, with its workflow, its subject, its brief, and its title if you give one |
| `runs_list` | gives every run, and where it is, but the tickets that are not in the queue |
| `runs_show` | gives one run, with its last report and its questions |
| `runs_journal` | gives the journal of a run, a cleaned one too, in parts: its index, or with `to` or `points` whole entries, every report and message, and each conversation lost, in order, each with its time. With `points`, a list of kinds such as `["question", "finding"]`, only the points of these kinds. `next` says where the rest begins. An agent reads it too, in the same parts, with `task_journal`: its own run, or another one that it names with `run` |
| `runs_say` | gives your words to the agent of a run: an answer, or a message while it works. A paused run goes on when its agent is still there, or keeps its conversation, which a new process takes on with your words |
| `runs_restart` | starts the task of a paused run again: an agent that keeps its conversation goes on with it. With a state, has a run go on there, and gives your words to its agent: one at work has its agent stopped first, and one that ended goes back to the queue, at the place it had. What was done before it stays |
| `runs_stop` | stops a run for good. Its branch, its worktree and its pull request stay |
| `runs_clean` | is the end of a run that ended or was stopped, once you are done with it: flow removes the worktree that it made, unless it holds changes in no commit, and the run leaves every list. Its journal is kept in `cleaned/`, in the folder of the runs. It also takes a ticket away |
| `runs_tickets` | gives the tickets, the runs that are not started, in the order in which they start, with what each one waits for, and why one cannot start, such as a wrong workflow |
| `runs_add_ticket` | writes a ticket, with what `runs_start` takes and the runs that it comes after. It is to sort: flow does not start it |
| `runs_change_ticket` | changes a ticket: its run, the runs that it comes after, its place, and whether it is to sort. This is how you let it start |
| `runs_merged` | says that the work of a run is merged, before or after its clean: the tickets that waited for it alone go in the queue |
| `runs_parallel`, `runs_set_parallel` | give and change how many runs work at once |

A run is a piece of work that goes through a workflow, in one repository, in a worktree that flow makes, and removes once
you clean the run. It has:

- **a subject**, a short name on one line, such as `#12`, `api#12` or `fix-login`: the run and its branch take their name
  from it, such as `flow-12`, and the news show it;
- **a brief**, what to do, as long as needed: an issue for the agents to read, such as `#12` or `4thlabs/api#12`, your
  own words, or both. The pull request closes the issue that the run does in full, and refers to the others. For an
  issue that takes several repositories, start one run in each, and say in each brief the part that it takes;
- **a title**, if you give one, what the lists call the run, such as the title of its issue: one line of 100
  characters at most. flow asks no forge for it. Without one, the lists show the subject.

It is:

| Status | What it means |
| --- | --- |
| `queued` | it waits for a place |
| `working` | an agent is at work |
| `asking` | it waits for your answer, and leaves its place to another run |
| `paused` | its agent stopped, or something failed. It keeps its place, and waits for you to write to its agent, restart it or stop it |
| `waiting` | flow opened its pull request itself, and waits for its checks, with no agent and no place |
| `ready` | its checks are green: merge its pull request, and flow sees it and goes on. Or send it back with `runs_restart`, a state and your words. No agent, no place |
| `ended` | it went through its workflow, and waits for you, with no agent and no place, until you clean it. `runs_restart` with a state takes it again, in its worktree: its pull request goes on |
| `stopped` | you stopped it |

A **ticket** is a run that you write down before it starts. flow starts none until you say so, and you can change it
until then: what it does, its order, and the runs that it comes after. A ticket that comes after another run starts
once you say that the work of that run is merged: its end, a stop or a clean is not enough, nor a merge that flow saw
itself. If you send a merged run back to work, what comes after it and has not started waits again.

When flow stops, the agents go on, and it finds its runs again at its next start. An agent that ended its task meanwhile
could not report it: flow then asks it for its report. When the machine restarts, the agents stop too: start flow, join it,
and restart the paused runs. An agent that keeps its conversation goes on with it.

With `page` in its settings, flow also serves a page at its address, such as <http://127.0.0.1:4170>: it draws each
workflow, with the guards of its ways out, and the tasks that its tasks may ask: who asks them and how many times.

A UI also reads the conversation of each agent of a run, live: what the model writes, each tool that it uses with what
it was given and what came back, each file that it changes, the words that it gets, yours and flow's apart, and the end
of each turn. Each conversation of a run is listed, those whose task ended too: an agent that does not keep its
conversation has one for each task. A long text or result comes cut, and says how much was left out. Nothing is masked
in it: a secret that an agent read shows, to whoever has the token. The UI can open a conversation at its end, and go
back from there. These routes are no tools of your session: a conversation would fill its context. A cleaned run's
conversations are not served.

The tools of your session are routes too, under `/api`, for a UI that calls them over HTTP with the same token, and
follows the changes of the runs at `/api/events`, and reads what the branch of a run changes at
`/api/runs/{run}/changes`. They answer your machine only, and a page of their own origin: a page of any site, open in
your browser, can send to 127.0.0.1, but has no token. `origins = ["http://127.0.0.1:8790"]` in the
settings names the pages of other origins that may call them too, such as the page of a server of development. The tools of the agents and their hooks
take no token, and are no routes. [The tools](docs/server.md#the-tools-and-the-routes) says each route.

They also give a UI terminals, each with your shell, the one of `SHELL`, in the worktree of a run or in a folder that
you name. The UI can close, reload or lose its connection, and finds a terminal again with at least the last MiB that it
printed, and in the modes that its program had set. A terminal ends when you close it, or with flow: it gets `SIGHUP`,
as from any terminal that is closed, and is killed after 5 s. Its shell does not get the variables that hold the token
of flow or of a forge, nothing of it is logged, and it is no tool, for your session or for an agent. Whoever has the
token has a shell on your machine. [More on them](docs/terminals.md).

To reach these routes from another machine, `[ui]` in the settings gives them a second address, which serves them and
the page alone, and where none answers without the token. Your session's tools, the agents' tools and their hooks stay
on `listen`. Put that address behind a reverse proxy with TLS, which passes on the `Host` (nginx: `proxy_set_header
Host $host`), or a tunnel: else the token goes in clear. `hosts` names the host of the proxy. The page does not work
there yet: it reads with no token.

```toml
[ui]
listen = "0.0.0.0:4171"
hosts  = ["flow.example.com"]
```

## The workflows

**`fast`, for a small change**: one review, then the pull request.

```mermaid
flowchart LR
  Dev --> Review
  Dev -->|already done| End
  Review -->|nothing to fix| PR
  Review -->|to fix| Fix
  Fix --> PR
  PR -->|conflict, red CI, open thread| Fix
  PR -->|ready| End
  You([you]) -.->|runs_restart, with your words| Fix
```

**`ultra`, for the rest**: it reviews again after each serious fix, and fixes what is minor with no review after it. Once something serious was found, by a review or
by the pull request, such as a red job, a triage says whether what is serious again is of the family of an earlier
bug: a type of bug that comes back is studied before its next fix. From the third review, what else it finds serious
is fixed no more: the pull request lists it, for you to decide. What is serious at the pull request is always fixed,
else its CI stays red.
When you send the run to a state, the reviews count from there: a new work has its three reviews too.

```mermaid
flowchart LR
  Dev --> Review
  Dev -->|already done| End
  Review -->|nothing to fix| PR
  Review -->|minor| Fix
  Review -->|serious, the first time| Fix
  Review -->|serious again, until the third review| Triage
  Review -->|serious, after the third time| PR
  Triage -->|the same type of bug again| Study
  Triage -->|another bug| Fix
  Triage -->|another bug, of the third review| PR
  Study --> Fix
  Fix -->|serious| Review
  Fix -->|minor| PR
  PR -->|conflict, red CI, open thread| Fix
  PR -->|serious again| Triage
  PR -->|ready| End
  You([you]) -.->|runs_restart, with your words| Fix
```

**`experts`, for a change whose design or security is delicate**: as `fast`, and the developer asks an architect or a
specialist of security when it sees fit, twice each while it codes and once while it fixes. Their answers come back to
it, with no state of their own.

```mermaid
flowchart LR
  Dev --> Review
  Dev -->|already done| End
  Review -->|nothing to fix| PR
  Review -->|to fix| Fix
  Fix --> PR
  PR -->|conflict, red CI, open thread| Fix
  PR -->|ready| End
  Dev -.->|asks| Architect([architect])
  Dev -.->|asks| Security([security])
  Fix -.->|asks| Architect
  Fix -.->|asks| Security
  You([you]) -.->|runs_restart, with your words| Fix
```

**`team`, for a large work to split**: a lead splits the issue and decides, and codes nothing. In each of its turns, it
asks a developer to code each part, 6 times at most, an architect for a choice of design, twice, and a review before it
builds more on a part, 3 times. No commit reaches the pull request before a review that read it and found nothing
serious: when none that the lead asked for did, the run goes to one. What else a review finds, the lead fixes or the
pull request lists. After 4 turns of the lead, what is still to fix is told to you, with options.

```mermaid
flowchart LR
  Lead -->|a review read its last commit, nothing serious| PR
  Lead -->|already done| End
  Lead --> Review
  Review -->|nothing serious| PR
  Review -->|serious| Lead
  PR -->|conflict, red CI, open thread| Lead
  PR -->|ready| End
  Lead -.->|asks| Code([developer])
  Lead -.->|asks| Architect([architect])
  Lead -.->|asks| Reviewer([review])
  You([you]) -.->|runs_restart, with your words| Lead
```

In each, the pull request and its fixes go round until its CI is green, with no conflict and no open thread: when the
fixes do not work, an agent says why and asks you what to do, and they count again from your answer, or from when you
send the run to a state. A run ends at that pull request, and the merge is yours.
You are then told what the agents did otherwise than asked, what they saw outside their task, and what is left open:
no issue is opened for you. For a change that you want then, `runs_restart` with the state `Fix`, or `Lead` in `team`,
and your words has the run go on, and it ends at the pull request again.
A run on a subject that had others, such as `flow-12-2` after `flow-12`, gives their names to its first task, the
developer or the lead, which reads in their journals what they did, what they found and what you said.

## Write a workflow

In this repository, Claude Code has the skill `create-workflow` for it: say what the workflow must do. By hand:

A workflow is a folder of `workflows/`, whose name is its own. It has a `workflow.toml`, and the prompts of its tasks. This
one has a text written, then checked, 3 times at most:

```toml
description = "Writes a text, and has it checked 3 times at most."
first       = "Write"

# `stateless = false`: the same conversation for all its tasks. Else each task has a new one.
[agents]
writer = { cli = "claude", model = "claude-opus-5-6", effort = "medium", stateless = false, system = ["../shared/rules.md"] }
reader = { cli = "claude", model = "claude-sonnet-5-5", effort = "medium", system = ["../shared/rules.md"] }

[tasks]
write = { prompt = "prompts/write.md", agent = "writer" }
check = { prompt = "prompts/check.md", agent = "reader" }

# Names for the guards and the prompts.
[let]
findings = "report.points('finding')"
checks   = "size(all.check)"

[state.Write]
do   = "write"
next = [{ id = "W1", to = "Check" }]

[state.Check]
do   = "check"
next = [
  { id = "C1", if = "size(findings) == 0 || checks >= 3", to = "End" },
  { id = "C2", to = "Write" },
]

[state.End]

# What a report may tell, besides a `question`: the agents read it.
[points.finding]
about = "Something to fix."
keys.text   = "text: What is wrong."
keys.id     = "id: Its name."
keys.detail = "text?: What shows it."
```

- **A state does a task, then takes the first line of `next` whose `if` holds.** The last line has none.
- **An `if` is a [CEL](https://cel.dev) expression on the memory that flow keeps of the run**: `report`, the one that
  comes, `previous`, the one that led to the state, `last.<task>` and `all.<task>`, and your messages in
  `last.maintainer` and `all.maintainer`. `xs.since(r)` gives those of a list that came after `r`, `latest(a, b)` the
  one that came last, and `xs.points('a', 'b')` the points of these kinds of every report of a list, in the order of the
  journal, and `xs.points()` all of them. flow rebuilds it from the journal. Every task ends with the same form of
  report: an outcome, a summary, and points such as a `finding` or a `question`.
- **`[points]` declares the kinds of points**, with their keys and what they mean: flow tells the agents, and refuses
  any other. `question` is flow's own.
- **A prompt is a text with the same expressions**, between `{{` and `}}`: `Fix this in {{run.worktree}}: {{last.check.points('finding')}}`, as the last report of
  `check` is in `last.check`. `run` holds what only flow knows, such as `run.worktree`, and `run.earlier` the names of
  the earlier runs of the same repository and subject, oldest first, which `task_journal` reads.
- **An agent asks you by its report**, when its prompt says to ask. No state is needed for it.
- **An agent may ask another task**, when its task says so with `asks`, as `write = { ..., asks = { check = 2 } }`: it
  reports `needs_answer`, flow starts that task with the question, and gives its report to the agent that asked, which
  goes on. No state is needed for it either, and the answer is in `last.check`. flow tells the agent after its prompt
  whom it may ask, with the `about` of each task, what it is for, and how many times are left.
- **flow can take care of the pull request itself, with no agent**, when a task names a text with `forge`, in place of
  `prompt` and `agent`. Its first line is the title, and the rest the description:

  ```toml
  [tasks]
  publish = { forge = "prompts/publish.md" }

  [state.Publish]
  do   = "publish"
  next = [
    { id = "P1", if = "report.outcome == 'failed'", to = "Write" },
    { id = "P2", to = "End" },
  ]
  ```

  flow rebases the branch, pushes it, opens the pull request, and waits for its checks. Red or in conflict, it ends the
  task as `failed`, and the prompt of `write` reads why in `last.publish.summary`. Green, it tells you, once, and waits
  for you to merge: the run then goes on. If you close the pull request, the run stops. flow reads no comment and no
  review. It knows GitHub, with the token of the settings.
  [More on it](docs/runs.md#the-pull-request-of-a-run).
- **A kind of point has its rules**, under `[points.<kind>.check]`: each is a CEL expression on `point` that must
  hold, and its key tells the agent what it broke, for it to mend its report.

Give it its cases in `cases.toml`, next to it: from a state, with such reports, the line that it takes.

```toml
most = 6   # the most tasks before you are told, when each check finds something: 3 writes and 3 checks

[[case]]
state   = "Check"
journal = [{ task = "write" }, { task = "check", points = [{ kind = "finding", id = "F1" }] }]
expect  = "C2"

[[case]]
state   = "Check"
journal = [{ task = "check", points = [{ kind = "finding", id = "F1" }] }, { task = "check", points = [{ kind = "finding", id = "F1" }] }, { task = "check", points = [{ kind = "finding", id = "F1" }] }]
expect  = "C1"
```

Then test it with `flow test`, from the program of a release or of a build:

```bash
flow/flow test flow/workflows/<name>
target/release/flow test workflows/<name> --runs 300
```

It takes the cases of `cases.toml`, then 40 runs with random reports. Now and then, it sends a run to a state, as you
can: a state that no line reaches is valid. Each run must end, or come to the task that `stuck` names in `cases.toml`,
which asks you what to do. More than `most` tasks before one or the other is a failure too, and so is a prompt that
gives two reports of the same task, such as `{{all.write}}` once there are two: the journal grows with the run, and a
prompt has 120 KiB at most. A prompt gives the last report, and the agent reads the rest with the tool `task_journal`.
`--runs N` takes N runs, and each line of `next` must then be taken at least once. `--seed S` takes again the run of one
seed, the one that a failure names. It gives each failure with its place and its seed, and fails when one does.

With the sources, the tests of `flow-core` do the same, with `FLOW_RUNS` and `FLOW_SEED` in place of `--runs` and
`--seed`. `FLOW_WORKFLOWS` gives the folder of your workflows, `workflows/` when left out:

```bash
FLOW_WORKFLOW=<its folder> cargo test -p flow-core --test cases
FLOW_WORKFLOW=<its folder> FLOW_RUNS=300 cargo test --release -p flow-core --test simulation
```

## Read more

- [The format of a workflow](docs/workflow-format.md): how one is written, and why it is so.
- [The runs](docs/runs.md): how flow takes one through a workflow, its journal, its queue and its pull request.
- [The agents](docs/agents.md): how flow starts one, writes to it and reads its conversation.
- [The server](docs/server.md): the settings, the tools, the routes and their token.
- [The page](docs/web.md): how to work on it, and its rules.
- [The terminals](docs/terminals.md): what the UI gets of them, and when they end.
- [The UI](docs/ui.md): its look, its theme, and how to work on it.
- [The coding rules](docs/CODING_RULES.md), and [the guide of the agents](AGENTS.md) that work on this repository.
