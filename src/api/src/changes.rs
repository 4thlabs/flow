//! What the branch of a run changes, against main, as the UI shows it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What the branch of a run changes: its commits from main, and what its worktree holds in no commit. Each list holds
/// 500 entries at most, and a patch is left out past its bounds, as the answer travels whole and the UI reads all of it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Changes {
    /// The full hash of the commit where the branch left main: the last one that its `HEAD` shares with
    /// `origin/HEAD`, or with `origin/main` when the repository has no `origin/HEAD`. flow does not fetch for it.
    pub base: String,
    /// The full hash of the `HEAD` of the worktree, when it was read: every list is of these two commits, even when the
    /// agent commits meanwhile.
    pub head: String,
    /// Each file that the commits change from `base` to `head`, in the order of git. A file with no `patch` that is not
    /// `binary` is folded: its patch is over 64 KiB or 2,000 lines, or past the 1 MiB of patches of one answer.
    pub files: Vec<ChangedFile>,
    /// The path of each file that the worktree changes and holds in no commit, tracked or not, with no patch. An
    /// untracked folder is one path, which ends with `/`.
    pub uncommitted: Vec<String>,
    /// How many entries of `files` and of `uncommitted` are past their bound, at least: a read of git is cut past a
    /// few MiB, and what it did not read is not counted.
    pub left_out: u32,
}

/// A file that the commits of a branch change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedFile {
    /// Its path in the repository, at `head`, or at `base` when it is removed.
    pub path: String,
    /// Its path at `base`, when it is renamed.
    pub old_path: Option<String>,
    /// What became of it.
    pub change: FileChange,
    /// How many lines it adds, 0 when it is binary.
    pub added: u32,
    /// How many lines it removes, 0 when it is binary.
    pub removed: u32,
    /// Whether git takes it for binary: it is then named only, with no patch.
    pub binary: bool,
    /// Its patch, as `git diff` gives it, from its line `diff --git `. Left out when it is binary or folded.
    pub patch: Option<String>,
}

/// What became of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileChange {
    /// It is new.
    Added,
    /// It is gone.
    Removed,
    /// Its content or its mode changed.
    Changed,
    /// It moved, and may have changed too.
    Renamed,
}
