//! Goes through the cases of each workflow, given in its `cases.toml`: the transition that each takes, and what its
//! `let` give. The crate flow-test checks them, as `flow test` does for one workflow.
//!
//! ```bash
//! cargo test -p flow-core --test cases
//! ```
//!
//! - `FLOW_WORKFLOWS=<folder>` reads the workflows of another folder than `workflows/`;
//! - `FLOW_WORKFLOW=ultra` takes one workflow only.

use flow_core::workflow::Loaded;
use flow_test::Cases;
use folders::folders;

#[path = "fixtures/folders.rs"]
mod folders;

#[test]
fn each_workflow_takes_its_cases() {
    let mut wrong = Vec::new();

    for (name, folder) in folders() {
        let loaded = Loaded::open(&folder).unwrap_or_else(|error| panic!("{error}"));

        match Cases::open(&folder) {
            Ok(cases) => wrong.extend(cases.wrong(&name, &loaded.workflow)),
            Err(failure) => wrong.push(failure.to_string()),
        }
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
