//! What the user sees of a run that is not started yet.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::NewRun;

/// A ticket: a run that flow keeps, and that is not started yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Ticket {
    /// Its name, which the run keeps once it is started, and which the other tools take.
    pub name: String,
    /// The run to start, as it was given.
    pub run: NewRun,
    /// Whether it is still to sort: flow does not start it before the user allows it.
    pub to_sort: bool,
    /// The names of the runs, started or not, whose work must be merged before it starts.
    pub after: Vec<String>,
    /// Those of `after` whose work is not merged yet. With none, and once it is no longer to sort, it is in the queue.
    pub waits_for: Vec<String>,
}
