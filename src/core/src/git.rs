//! What flow asks git.

use std::path::Path;
use std::process::Output;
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

/// The branch of `worktree`.
pub(crate) async fn branch(worktree: &Path) -> Result<String, GitError> {
    let branch = git(worktree, &["branch", "--show-current"]).await?;

    match branch.is_empty() {
        true => Err(GitError(format!("{} is on no branch", worktree.display()))),
        false => Ok(branch),
    }
}

/// What git prints, when it succeeds.
async fn git(worktree: &Path, args: &[&str]) -> Result<String, GitError> {
    let output = run(worktree, args).await?;

    if !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr);

        return Err(failed(worktree, args, why.trim()));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// What git gives, whether it succeeds or not.
async fn run(worktree: &Path, args: &[&str]) -> Result<Output, GitError> {
    let mut git = Command::new("git");

    git.arg("-C").arg(worktree).args(args).kill_on_drop(true);

    for name in CALLER {
        git.env_remove(name);
    }

    timeout(TIMEOUT, git.output())
        .await
        .map_err(|_| failed(worktree, args, &format!("it did not end in {TIMEOUT:?}")))?
        .map_err(|error| failed(worktree, args, &error.to_string()))
}

fn failed(worktree: &Path, args: &[&str], why: &str) -> GitError {
    let args = args.join(" ");

    GitError(format!("git {args} in {}: {why}", worktree.display()))
}
