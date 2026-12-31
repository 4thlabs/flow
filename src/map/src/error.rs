//! Why a workflow cannot be laid out: a name that names nothing, or two states, as the detail comes over the wire, or
//! a size that the measure gives wrong.

use std::{error::Error, fmt};

/// What keeps a workflow from its map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Two states or more have this name.
    Twice {
        /// The name.
        state: String,
    },
    /// The size that the measure gives to a text is not a number, is negative, or is too large to lay out.
    Size {
        /// The text.
        text: String,
    },
    /// The first state names no state.
    First {
        /// The name it gives.
        first: String,
    },
    /// The task of a state names no task.
    Task {
        /// The state.
        state: String,
        /// The name it gives.
        task: String,
    },
    /// A task asks a name that names no task.
    Asked {
        /// The task that asks.
        task: String,
        /// The name it asks.
        asked: String,
    },
    /// A way out goes to a name that names no state.
    To {
        /// The state it leaves.
        from: String,
        /// Its id.
        id: String,
        /// The name it goes to.
        to: String,
    },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Twice { state } => write!(f, "two states are named `{state}`"),
            Self::Size { text } => write!(f, "the size measured for `{text}` cannot be laid out"),
            Self::First { first } => write!(f, "the first state `{first}` is no state"),
            Self::Task { state, task } => write!(f, "the task `{task}` of `{state}` is no task"),
            Self::Asked { task, asked } => write!(f, "`{task}` asks `{asked}`, which is no task"),
            Self::To { from, id, to } => {
                write!(f, "`{id}` of `{from}` goes to `{to}`, which is no state")
            }
        }
    }
}

/// Why a workflow cannot be laid out: each of its problems, in the order of the detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapError {
    /// Its problems, at least one.
    pub problems: Vec<Problem>,
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the workflow cannot be laid out: ")?;

        for (i, problem) in self.problems.iter().enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }

            write!(f, "{problem}")?;
        }

        Ok(())
    }
}

impl Error for MapError {}
