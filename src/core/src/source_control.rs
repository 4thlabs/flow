//! What keeps the work of a run, and shares it: the trait [`SourceControl`], and [`Git`].

mod git;

use std::error::Error;
use std::fmt;
use std::path::Path;

pub use git::Git;

/// Brings the branch of a worktree up to date, and shares it.
pub trait SourceControl: Clone + Send + Sync + 'static {
    /// Puts the work of the branch of `worktree` on the last state of the default branch of its remote, and pushes it. It
    /// can be done again at any time: what is up to date is not pushed.
    ///
    /// # Errors
    ///
    /// A [`SourceError::Refused`] when the work does not go on the default branch, such as with a conflict, or the remote
    /// does not take it: the worktree is then as it was. A [`SourceError::NoAnswer`] when the remote did not answer.
    fn bring_up_to_date(
        &self,
        worktree: &Path,
    ) -> impl Future<Output = Result<UpToDate, SourceError>> + Send;
}

/// A branch that is on the last state of the default branch, and pushed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpToDate {
    /// The URL of the remote. It may hold the password that the user wrote in it: it is for no log and no message.
    pub remote: String,
    /// The branch of the worktree.
    pub branch: String,
    /// The default branch of the remote.
    pub base: String,
    /// Whether something was pushed: not when the remote had it all already.
    pub pushed: bool,
}

/// Why a branch was not brought up to date. What the source control said holds no password of a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    /// It was refused, with what the source control said, for the agent.
    Refused(String),
    /// The remote did not answer: it may later.
    NoAnswer(String),
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(why) | Self::NoAnswer(why) => f.write_str(why),
        }
    }
}

impl Error for SourceError {}
