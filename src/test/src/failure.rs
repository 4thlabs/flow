//! What goes wrong in the tests of a workflow: a `cases.toml` that cannot be read, a run that goes wrong, or a line
//! that no run takes.

use std::error::Error;
use std::path::PathBuf;
use std::{fmt, io};

use flow_core::CheckError;
use flow_core::workflow::EvalError;

/// What goes wrong in the tests of a workflow, with its place.
#[derive(Debug)]
pub enum Failure {
    /// `cases.toml` cannot be read.
    Read {
        /// The file.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// `cases.toml` is not of its form.
    Form {
        /// The file.
        path: PathBuf,
        /// What is wrong, with its place in the file.
        source: toml::de::Error,
    },
    /// A random run goes wrong: the same seed gives the same run.
    Run {
        /// The name of the workflow.
        workflow: String,
        /// The seed of the run.
        seed: u64,
        /// What goes wrong, boxed as it is much larger than the other failures.
        wrong: Box<Wrong>,
    },
    /// Lines of `next` that no run takes, by their `id`, when many runs were asked.
    NeverTaken {
        /// The name of the workflow.
        workflow: String,
        /// The lines.
        lines: Vec<String>,
    },
}

/// What goes wrong in a random run.
#[derive(Debug)]
pub enum Wrong {
    /// The prompt of a task cannot be filled.
    Prompt {
        /// The task.
        task: String,
        /// Why.
        source: EvalError,
    },
    /// A guard of a state cannot be evaluated, or gives neither true nor false.
    Guard {
        /// The state.
        state: String,
        /// Why.
        source: EvalError,
    },
    /// The workflow refuses a question that its task may ask.
    Asks {
        /// The task that asks.
        task: String,
        /// The task asked.
        to: String,
        /// Why.
        source: CheckError,
    },
    /// The workflow takes a question more than its task may ask.
    AsksMore {
        /// The task that asks.
        task: String,
        /// The task asked.
        to: String,
        /// How many times it may ask, from its `asks`.
        most: u32,
    },
    /// The prompt of the task asked does not give the question.
    NoQuestion {
        /// The task that asks.
        task: String,
        /// The task asked.
        to: String,
    },
    /// The prompt of a task gives two reports of the same task, or more: a prompt gives the last one, and its agent
    /// reads the others with `task_journal`.
    Twice {
        /// The task of the prompt.
        task: String,
        /// The task whose reports it gives.
        twice: String,
        /// The entries of those reports, by their `n`.
        entries: Vec<i64>,
    },
    /// A rule of the workflow has no value, or it refuses each report that a made-up agent mends.
    Report(CheckError),
    /// The run goes round, with nobody told.
    GoesRound,
    /// The hard run, where each task finds something, does more tasks with the maintainer told nothing than `most`.
    Quiet(u32),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Form { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Run {
                workflow,
                seed,
                wrong,
            } => write!(f, "{workflow}, seed {seed}: {wrong}"),
            Self::NeverTaken { workflow, lines } => write!(f, "{workflow}: never taken: {lines:?}"),
        }
    }
}

impl Error for Failure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::Form { source, .. } => Some(source),
            Self::Run { wrong, .. } => Some(wrong.as_ref()),
            Self::NeverTaken { .. } => None,
        }
    }
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Prompt { task, source } => write!(f, "the prompt of {task}: {source}"),
            Self::Guard { state, source } => write!(f, "{state}: {source}"),
            Self::Asks { task, to, source } => write!(f, "{task} asks {to}: {source}"),
            Self::AsksMore { task, to, most } => {
                write!(f, "{task} asks {to} more than {most} times")
            }
            Self::NoQuestion { task, to } => {
                write!(f, "the prompt of {to} does not give the question of {task}")
            }
            Self::Twice {
                task,
                twice,
                entries,
            } => write!(
                f,
                "the prompt of {task} gives the reports {entries:?} of {twice}: it gives the last one, and the agent \
                 reads the others with task_journal"
            ),
            Self::Report(source) => source.fmt(f),
            Self::GoesRound => write!(f, "the run goes round, with nobody told"),
            Self::Quiet(quiet) => write!(f, "{quiet} tasks with the maintainer told nothing"),
        }
    }
}

impl Error for Wrong {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Prompt { source, .. } | Self::Guard { source, .. } => Some(source),
            Self::Asks { source, .. } | Self::Report(source) => Some(source),
            Self::AsksMore { .. }
            | Self::NoQuestion { .. }
            | Self::Twice { .. }
            | Self::GoesRound
            | Self::Quiet(_) => None,
        }
    }
}
