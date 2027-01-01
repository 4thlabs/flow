//! What the user sees and changes of a run that is not started yet.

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
    /// Those of `after` whose work is not merged yet. With none, and once it is no longer to sort, it is in the queue,
    /// unless it has a `problem`.
    pub waits_for: Vec<String>,
    /// Why it cannot start, such as a workflow that is wrong or gone. Left out when there is none. Mend it, then change
    /// the ticket or let it start again with `to_sort: false`: flow then reads the workflow again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A ticket to write. It is to sort.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewTicket {
    /// The run to start, once the user lets it.
    pub run: NewRun,
    /// The names of the runs, started or not, whose work must be merged before it starts. Left out, there is none.
    #[serde(default)]
    pub after: Vec<String>,
}

/// What to change of a ticket. What is left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TicketChange {
    /// The whole run to start, in place of what it was: take the `run` of the ticket, and change what you want in it. The
    /// ticket keeps its name, even with another subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<NewRun>,
    /// `false` lets it start, as soon as it waits for nothing and has a place: only when the user says to. `true` takes
    /// it back to sort, and flow does not start it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_sort: Option<bool>,
    /// The names of all the runs, started or not, whose work must be merged before it starts, in place of those before:
    /// `[]` for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Vec<String>>,
    /// Its new place in the order: the first ticket that may start does so first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

/// A place in the order of the tickets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Just before another ticket, of this name.
    Before(String),
    /// After all the others.
    Last,
}
