//! What keeps the work of a run, and shares it: the trait [`SourceControl`], [`Git`], and
//! [`OrcaWorktrees`], with which Orca makes the worktrees.

mod git;
mod orca;

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use flow_api::Changes;

use crate::changes::ChangesError;

pub use git::Git;
pub use orca::OrcaWorktrees;

/// Makes the worktree of a run, reads its changes, shares its branch, and removes it.
pub trait SourceControl: Clone + Send + Sync + 'static {
    /// Makes a worktree of the repository `repo`, such as `4thlabs/flow`, from the last state of its default branch, on a
    /// new branch. It is called `name`, or almost when that one is taken and the source control finds another one.
    ///
    /// # Errors
    ///
    /// When the source control does not know the repository, or the worktree is not made, such as for a name that is
    /// taken when it tries no other.
    fn make_worktree(
        &self,
        repo: &str,
        name: &str,
    ) -> impl Future<Output = Result<PathBuf, SourceError>> + Send;

    /// Removes a worktree that [`SourceControl::make_worktree`] made, and its branch when it is merged. A branch that is
    /// not merged stays, and so does a worktree with changes that are in no commit. Commits on no branch are not kept.
    ///
    /// # Errors
    ///
    /// When the worktree stays.
    fn remove_worktree(
        &self,
        worktree: &Path,
    ) -> impl Future<Output = Result<(), SourceError>> + Send;

    /// What the branch of `worktree` changes against the default branch. It only reads, and never waits for an agent that
    /// works there, nor for the network.
    ///
    /// # Errors
    ///
    /// When the worktree is gone, its repository has no main, or git fails.
    fn changes(
        &self,
        worktree: &Path,
    ) -> impl Future<Output = Result<Changes, ChangesError>> + Send;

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

/// Why a source control did not do what it was asked. What it said holds no password of a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    /// It was refused, with what the source control said, for the agent or the user.
    Refused(String),
    /// There was no answer, such as from the remote: there may be one later.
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
