# AGENTS.md

Guidance for AI coding agents working in this repository.

flow orchestrates a team of coding agents, from workflows written as data: TOML files, whose guards are CEL expressions.
It is a server in Rust, that Claude Code sessions reach by MCP. It starts the agents, takes their reports, decides the
next step, and passes their questions to the maintainer. It takes a run through its workflow, from the reports of its
agents, which it starts in Orca.

The maintainer writes in French: answer in French. Code, comments, docs and commit messages are in English.

## Read first

`README.md` says what flow does and how to use it. Each document of `docs/` has one subject. Read the ones that your
change touches before it, and change them in the same commit when what they say changes:

- `docs/workflow-format.md`: the format of a workflow, and nothing else. It holds what somebody who writes a workflow
  reads: its file, its guards, its prompts, its points, its cases, and what an expression can read.
- `docs/runs.md`: how flow takes a run through a workflow: the journal, the queue, the tickets, the worktree, the pull
  request, and the words of the user.
- `docs/agents.md`: how flow starts an agent, writes to it and reads its conversation.
- `docs/server.md`: the settings, the tools, the routes and their token.
- `docs/terminals.md`: the terminals that flow gives a UI.
- `docs/ui.md`: the UI. `docs/web.md`: the page.

A route, a tool, a setting, a screen or a behaviour of flow never goes in `docs/workflow-format.md`. A subject that none
of them has gets a document of its own, with its line here.

- **The engine names no workflow, state, task or guard.** What is particular to a loop goes in its TOML file or its
  prompts, never in Rust.
- **The workflows of `workflows/` are examples, and the maintainer's own: flow does not depend on them.** A change of a
  workflow changes its folder only: its TOML, its prompts and its `cases.toml`. No test of the engine reads one: each
  writes its own small workflow, in `src/core/tests/fixtures/`, as `TRANSLATION` does.
- **`docs/workflow-format.md` is for any workflow**: it names no workflow of `workflows/`, nor a
  state, a task, a guard or a kind of point of one. Its examples take neutral names, as the workflow of the README
  does. What a workflow of `workflows/` does is in the README, and why in its TOML and its prompts.
- **The skills of `.claude/skills/` are generic, as the engine is**: each is for any workflow, and names no state, task,
  kind of point or rule of one of `workflows/`. Its examples take neutral names, as the workflow of the README does.
- **A guard reads the memory that flow keeps of a run, and nothing else**, and no model evaluates it. flow rebuilds
  it from the journal, which stays the only truth: a workflow writes none.
- **After a change of a workflow, test it again** before saying that it works.
  `cargo test -p flow-core --test cases` takes the cases of its `cases.toml`, and
  `FLOW_RUNS=8000 cargo test --release -p flow-core --test simulation` goes through each one at random, with made-up
  reports. `FLOW_WORKFLOW=ultra` takes one only, and `FLOW_WORKFLOWS=<folder>` those of another folder.

## Layout

```
src/api/      flow-api: the contract, declared with quoll: the routes and their types, with no logic
src/core/     flow-core: the engine, with the workflows, their guards and the journal, and what runs the agents
src/server/   flow-server: the program `flow`, which implements the contract on the engine
src/ui/       flow-ui: the UI in nsh, native and web from one source
src/map/      flow-map: the layout of a workflow as a metro map, a pure function that the UI draws
workflows/    examples of workflows, and the maintainer's, each in its folder, and what they share: the texts of the agents
docs/         the documents, one subject each, and the coding rules
```

[quoll](https://github.com/4thlabs/quoll) makes the server's traits from the contract, and serves its routes as MCP
tools: a new tool is a new route, with no MCP code. Its guides are in its `docs/guides/`.

## Build and test

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
```

All three pass before a commit, and the CI runs the same. The version is in the root `Cargo.toml` only. `--all-features`
builds the window of `flow-server`, its feature `window`, which needs GTK 4 on Linux: the CI has it. Without GTK, run
the two without `--all-features`.

After a change of `src/core/src/runner/host/orca.rs`, run its test in the real Orca too: it starts a Claude, for
some seconds.

```bash
cargo test -p flow-core --test orca -- --ignored
```

## Run it

```bash
cargo run -p flow-server -- token
cargo run -p flow-server -- serve flow.toml
claude mcp add --scope user --transport http flow http://127.0.0.1:4170/mcp --header "Authorization: Bearer <token>"
```

`token` prints the token, and the line `token_hash = ...` to put at the root of `flow.toml`: the tools of the runs take
the token. The settings, `flow.toml`, are in `docs/server.md`. Then ask a session in Orca to join flow: it gets
the questions.

The window of the UI, built with `--features window`: `window flow.toml` serves the runs as `serve` does until it is
closed, and `window --server <url>` shows another flow, with its token in `FLOW_TOKEN` or in the file of `--token-file`.

```bash
cargo run -p flow-server --features window -- window flow.toml
```

## Repository

- Every change goes through a pull request: `main` takes no direct push, except the first commit.
- A pull request closes its issue with `Closes #N`. It is merged with a rebase, and its branch deleted.
- An issue is the spec of its work: when a decision changes it, its body is edited, not commented.
