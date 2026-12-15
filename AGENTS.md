# AGENTS.md

Guidance for AI coding agents working in this repository.

flow orchestrates a team of coding agents, from workflows written as data: TOML files, whose guards are CEL expressions.
It will be a server in Rust, that Claude Code sessions reach by MCP. It will start the agents, take their reports,
decide the next step, and pass their questions to the maintainer. Today it has the engine: it reads a workflow,
checks a report, keeps the journal, takes the next transition, fills a prompt, and starts an agent in Orca. Nothing puts
these together yet.

The maintainer writes in French: answer in French. Code, comments, docs and commit messages are in English.

## Read first

`docs/workflow-format.md` is the design: the decisions, the loop `ultra`, the report, the journal, the prompts, and the
order of the work. Read it before any change. When a decision changes, change the note in the same commit.

- **The engine names no workflow, state, task or guard.** What is particular to a loop goes in its TOML file or its
  prompts, never in Rust.
- **A guard reads the journal, and nothing else**, and no model evaluates it.
- **After a change of a workflow, test it again** before saying that it works.
  `FLOW_RUNS=8000 cargo test --release -p flow-core --test simulation` goes through each one at random, with made-up
  reports, and `FLOW_WORKFLOW=ultra` takes one only.

The first server, `4thlabs/flow-test` (archived), is a stock of code to take from, not the base. Read its `origin/main`.

## Layout

```
src/api/      flow-api: the contract, declared with quoll: the routes and their types, with no logic
src/core/     flow-core: the engine, with the workflows, their guards and the journal, and what runs the agents
src/server/   flow-server: the program `flow`, which implements the contract on the engine
workflows/    the workflows, each in its folder, and what they share: the texts of the agents
docs/         the design and the coding rules
```

[quoll](https://github.com/4thlabs/quoll) makes the server's traits from the contract, and serves its routes as MCP
tools: a new tool is a new route, with no MCP code. Its guides are in its `docs/guides/`.

## Build and test

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
```

All three pass before a commit, and the CI runs the same. The version is in the root `Cargo.toml` only.

After a change of `src/core/src/runner/orca.rs`, run its test in the real Orca too: it starts a Claude, for some seconds.

```bash
cargo test -p flow-core --test orca -- --ignored
```

## Repository

- Every change goes through a pull request: `main` takes no direct push, except the first commit.
- A pull request closes its issue with `Closes #N`. It is merged with a rebase, and its branch deleted.
- An issue is the spec of its work: when a decision changes it, its body is edited, not commented.
