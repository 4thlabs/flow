//! Goes through random runs of each workflow of `workflows/`, with made-up reports and no agent: each run must end, or
//! come to the task that its `cases.toml` names `stuck`, which tells the maintainer. The crate flow-test makes the runs,
//! as `flow test` does for one workflow.
//!
//! It goes through them only when one of the variables below is given, as their runs take minutes: else it prints that
//! it took none. `cargo test --workspace` leaves them to a job of the CI of their own, which goes through them with
//! `flow test` when `workflows/`, `src/core/`, `src/api/`, `src/test/`, `src/server/`, the root `Cargo.toml`,
//! `Cargo.lock` or the file of the CI change.
//!
//! ```bash
//! FLOW_RUNS=300 cargo test --release -p flow-core --test simulation
//! ```
//!
//! - `FLOW_WORKFLOWS=<folder>` reads the workflows of another folder than `workflows/`;
//! - `FLOW_WORKFLOW=ultra` takes one workflow only;
//! - `FLOW_RUNS=8000` goes through more runs, best with `--release`, and each line of `next` must then be taken: the
//!   40 runs of the default may not try a line that only a long way takes;
//! - `FLOW_SEED=12` goes only through the runs of one seed, such as the one of a failure.

use std::env;

use flow_core::workflow::Loaded;
use flow_test::{Cases, Seeds, simulate};
use folders::folders;

#[path = "fixtures/folders.rs"]
mod folders;

/// The number in the variable `name` of the environment.
fn number(name: &str) -> Option<u64> {
    let text = env::var(name).ok()?;

    Some(text.parse().expect("a number"))
}

/// The variables that ask for the simulation of a folder of workflows.
const ASKED_BY: [&str; 4] = ["FLOW_RUNS", "FLOW_SEED", "FLOW_WORKFLOW", "FLOW_WORKFLOWS"];

#[test]
fn every_run_ends_or_is_stuck() {
    // The workflows of `workflows/` are examples, not the engine: `cargo test --workspace` leaves them to a job of the
    // CI of their own, as their runs take minutes.
    if !ASKED_BY.iter().any(|name| env::var_os(name).is_some()) {
        println!(
            "no run of a workflow taken: give FLOW_RUNS, FLOW_SEED, FLOW_WORKFLOW or FLOW_WORKFLOWS, such as \
             `FLOW_RUNS=300 cargo test --release -p flow-core --test simulation`"
        );
        return;
    }

    let seeds = match (number("FLOW_SEED"), number("FLOW_RUNS")) {
        (Some(seed), _) => Seeds::One(seed),
        (None, Some(runs)) => Seeds::Runs(runs),
        (None, None) => Seeds::Default,
    };
    let mut failures = Vec::new();

    for (name, folder) in folders() {
        let loaded = Loaded::open(&folder).unwrap_or_else(|error| panic!("{error}"));
        let ran = Cases::open(&folder)
            .map_err(|failure| vec![failure])
            .and_then(|cases| simulate(&name, &loaded, &cases, seeds));

        match ran {
            Ok(summary) => {
                println!("{summary}");
                failures.extend(summary.never_taken().map(|failure| failure.to_string()));
            }
            Err(failed) => failures.extend(failed.iter().map(ToString::to_string)),
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
