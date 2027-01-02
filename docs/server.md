# The server

The settings of flow, its tools for the agents and for the session of the user, and its routes for a UI.

## The settings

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
variable only at a task with `forge`: it starts when it is not set, and the run is then paused, with why. The token is
in no journal, no log and no prompt. It is in the environment of flow: whoever runs a command as the user of flow, as
its agents do, can read it there.

## The tools and the routes

- **An MCP tool is a route of the contract**, declared with [quoll](https://github.com/4thlabs/quoll) in `flow-api`,
  which serves it as a tool. flow has no MCP code of its own.
- **The routes of the runs take a token, and a UI acts through them as the session of the user does.** One api, `Api`,
  holds them, in the group `Runs`, with `#[auth(Bearer)]`: the UI calls them over HTTP, and the session over MCP, with
  one handler for each. The settings hold the hash of the token. The tools of the agents and the hooks take none, as
  their agents can run any command. The workflows only read, and the page of a browser reads them with no token. See
  [The tools](#the-tools-and-the-routes) and [The page](web.md#what-flow-serves-and-why).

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
| `GET /api/workflows`, `GET /api/workflows/{workflow}` | `workflows_list`, `workflows_show` |

The routes of the terminals are in [their document](terminals.md), and are no tools.

The tools of the agents are the routes of `Agents`, which are served as tools only: an agent's request is no request of
a browser, and needs no route.

## Who may call them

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

## What a UI reads

- **`/api/events` says what changed, and carries no state**, for a UI: no tool. `{"kind": "run", "name": …}` once a run
  has written a change, a report, a state, a status, the user's words, a run put in the queue, ended or cleaned, or a
  ticket written, changed or that no longer waits for the same runs, and `{"kind": "parallel"}` once the number changed.
  The client reads again what changed: a run that it no longer finds has left the list. Each change is sent after it is
  written, and the stream subscribes before it answers: a client that reads everything once it is answered misses none.
  The stream ends when the client is late by more than the 256 changes that flow keeps, or when flow stops: the client
  follows it again, and reads everything again.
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
- **A run says since when it is in its status**, or, while it works, since it began the task of its state, in `since`,
  in RFC 3339 to the second, as the journal says its times.
- **A run says the task that its agent asked**, in `asked`, while that task is the one under way: once flow has acted
  on the report that asks, until a task reports its end, such as the answer, or the run is sent to a state. It is left
  out otherwise, and while no agent has the run, as when it is paused or over. It is the task that flow says is at
  work, from the reports that it acted on.

## The second address

- **A server in process serves them with the token alone**: `flow_server::api` gives the router of `Api` with no guard
  of `Host`, for the window that holds flow and calls no port. `Flow::local` serves it in the process, behind a token
  that it makes at each start and gives the window alone: the hash of the settings is not that token's.
- **The routes of `Api` are on `listen`, and on a second address when `[ui]` asks**, as for a window on a flow of
  another machine. That address serves them and the page alone, and other machines may reach it. The MCP tools, the
  tools of the agents and the hooks are never served there: the agents and the hooks take no token, and `/mcp` is for
  the session of this machine. No route answers there without the token, the workflows too: a request under `/api` that
  carries no `Bearer` token, as quoll reads it, gets the 401 of flow, an `Authorization` of another scheme too, and
  quoll checks the value of one that it carries. That layer goes once the page of the UI takes the token. `[ui]` needs
  `token_hash`, and flow does not start without it. Its `listen` is any address but the `listen` of flow. Its `hosts`
  are the names of host that it answers to besides this machine, names alone, compared to the `Host` with no case and no
  port: left out, it answers this machine only, as through a tunnel to 127.0.0.1. On `listen`, a name of `hosts` is
  refused.
- **The second address goes behind a reverse proxy with TLS, or a tunnel**: else the token would go in clear. The proxy
  passes on the `Host` of the browser, as nginx does with `proxy_set_header Host $host`: `X-Forwarded-Host` is not read.
- **The page is served there too, but does not work**: it reads the workflows with no token, which that address
  refuses. It works on `listen` until the UI replaces it.

## The tools of the session and of the agents

- **`runs_join` tells the session of the user how to use flow.** The instructions of `Api` at `/mcp` only name it,
  and say that its tools take the token. The agents get those of `Agents` at `/agent/mcp`, which name their two tools.
- **`workflows_list` reads the files at each call.** It gives, for a workflow that flow takes, its description and its
  numbers of states, of agents and of tasks asked, and a workflow that flow refuses too, with its problems.
  `workflows_show` gives one, with its states and their guards, its tasks with the tasks that each may ask, its
  agents, and its kinds of points, each with its keys, their forms and whether a point must give them, with no
  `question`: what the page draws, and what the UI reads the points of a run by.
- **An agent does not see the tools of the maintainer**: it could answer its own question, and flow would take it for
  the maintainer. It is against a mistake only: the agents take no token, and an agent can run any command, so it could
  read the token in the MCP settings of the user's session: those of flow hold only its hash.
- **An agent gets its address as it starts**, with the name of its run in the header `X-Flow-Run`, of its tools and of
  its hooks, and the name of its conversation in `X-Flow-Conversation`, of its tools: its hooks have it in their
  address. The name is encoded as in a URL, in both places, as a header holds ASCII only and a task may have another
  name. Neither is an argument of a tool, so the model never writes them, and a report never says its run. They are no
  credential either: the tools of the agents take none. `run` of `task_journal` is an argument, which names a run to
  read, never the agent's own.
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
