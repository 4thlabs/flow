//! What flow asks git.

use std::path::Path;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::timeout;

/// The longest that a call of git runs. One that fetches may be long.
const TIMEOUT: Duration = Duration::from_secs(120);

/// Why git did not do what it was asked, or does not tell the state of a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GitError(pub(crate) String);

/// What makes git answer for another repository than the one of the folder, as in a hook.
const CALLER: [&str; 3] = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"];

/// The full hash of the `HEAD` of `worktree`.
pub(crate) async fn head(worktree: &Path) -> Result<String, GitError> {
    git(worktree, &["rev-parse", "HEAD"]).await
}

/// Gets the last state of the branches of `origin` in the repository at `path`.
pub(crate) async fn fetch(path: &Path) -> Result<(), GitError> {
    git(path, &["fetch", "--quiet", "origin"]).await.map(drop)
}

/// Whether the repository at `path` has the branch `name`.
pub(crate) async fn has_branch(path: &Path, name: &str) -> Result<bool, GitError> {
    let reference = format!("refs/heads/{name}");
    let found = git(path, &["for-each-ref", "--format=%(refname)", &reference]).await?;

    Ok(!found.is_empty())
}

/// The branch of `worktree`.
pub(crate) async fn branch(worktree: &Path) -> Result<String, GitError> {
    let branch = git(worktree, &["branch", "--show-current"]).await?;

    match branch.is_empty() {
        true => Err(GitError(format!("{} is on no branch", worktree.display()))),
        false => Ok(branch),
    }
}

async fn git(worktree: &Path, args: &[&str]) -> Result<String, GitError> {
    let failed = |why: &str| {
        let args = args.join(" ");

        GitError(format!("git {args} in {}: {why}", worktree.display()))
    };
    let mut git = Command::new("git");

    git.arg("-C").arg(worktree).args(args).kill_on_drop(true);

    for name in CALLER {
        git.env_remove(name);
    }

    let output = timeout(TIMEOUT, git.output())
        .await
        .map_err(|_| failed(&format!("it did not end in {TIMEOUT:?}")))?
        .map_err(|error| failed(&error.to_string()))?;

    if !output.status.success() {
        return Err(failed(String::from_utf8_lossy(&output.stderr).trim()));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
