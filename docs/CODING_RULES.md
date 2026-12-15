# Coding rules

flow is a program in Rust, edition 2024, built with the latest stable Rust. The rules follow the
[Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) and the
[style guide](https://doc.rust-lang.org/style-guide/). Where they say it already, this file does not repeat them.

## Tooling

- `cargo fmt` with the default configuration. There is no `rustfmt.toml`.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` passes. A lint is allowed only on the item that
  needs it, with `#[expect(clippy::..., reason = "...")]`, never for the whole crate.
- The lints are in the root `Cargo.toml`, and each crate inherits them with `[lints] workspace = true`. They forbid
  `unsafe`: a need for it goes to the maintainer first.

## Crates, modules and dependencies

- A crate is in `src/<name>/` and is called `flow-<name>`: a crate called `core` would hide Rust's own.
- `flow-server` depends on the others, and none depends on it. `flow-core` takes the types of the contract from
  `flow-api`, which knows nothing of the engine.
- A handler of `flow-server` calls the engine and gives its answer: what flow decides is in `flow-core`.
- One subject per module, in `name.rs`, with its submodules in `name/`. There is no `mod.rs`.
- `lib.rs` holds the crate's docs, its modules and what it re-exports; the code lives in the modules. `main.rs`, in
  `flow-server`, holds `main`, which reads the command line and calls the rest.
- What no other crate uses is `pub(crate)` or private.
- A dependency is added when the code needs it, with `default-features = false`, only the features used, and a comment
  in `Cargo.toml` that says what it is for.

## Types and functions

- A value is checked once, where it enters, and becomes a type that cannot be wrong: the code after it does not check
  again.
- Types derive what they can: `Debug` always, then `Clone`, `PartialEq`, `Eq`, `Hash` and `Default` where they mean
  something.
- A function takes what it reads as `&str` or `&[T]`, and what it keeps by value.
- Async functions in traits are native. The `async-trait` crate is not used.
- Nothing blocks in async code. Work that blocks goes through `tokio::task::spawn_blocking`.

## Errors

- A failure that a file, an agent or the maintainer can cause is a `Result`, never a panic. `unwrap` and `expect` are
  for tests and for invariants the code itself guarantees, with an `expect` message saying which.
- Errors implement `std::error::Error` and `Display`. Their message is lowercase, with no final period, and keeps its
  `source()`.
- A `Drop` never panics: during another panic, it would abort the program and hide the first one.
- `?` carries an error up. `map_err` adds what the caller needs to know, and an error is never silently dropped.
- What checks a file or a report gives every problem, each with its place, not only the first. The form of a file is
  serde's, which stops at the first.

## Readability

- Short functions, early returns, `let ... else` rather than nesting.
- A blank line between the steps of a function: after its bindings, and around a block that has statements before or
  after it.
- Descriptive names, except the conventional ones (`T`, `E`, `i` in a loop, `cx` for a context).
- No commented-out code, no `todo!()` and no empty stubs in what is committed.
- Reuse before you write, and write each rule once: a decision computed in two places drifts apart, and a fix then lands
  in one only.

## Comments and docs

- Comments say why, not what.
- Every public item has a `///` comment, and each module a `//!` comment that says what it holds.
- `# Errors` says when a public function returns an error, `# Panics` when it may panic.

## Tests

- Unit tests sit beside the code, in `#[cfg(test)] mod tests`. What goes through the public API or the program is under
  `tests/`.
- A test runs what it claims. It awaits what it checks, and never uses a sleep to wait for it.
- A random test prints its seed when it fails, and can be run again with it.
- A fixed bug gets the test that fails without its fix.
