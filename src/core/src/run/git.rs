//! What git says of a worktree.

use std::path::Path;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::timeout;

use super::RunError;

/// The longest that a call of git runs.
const TIMEOUT: Duration = Duration::from_secs(30);

/// What makes git answer for another repository than the one of the folder, as in a hook.
const CALLER: [&str; 3] = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"];

/// The full hash of the `HEAD` of `worktree`.
pub(super) async fn head(worktree: &Path) -> Result<String, RunError> {
    git(worktree, &["rev-parse", "HEAD"]).await
}

/// The branch of `worktree`.
pub(super) async fn branch(worktree: &Path) -> Result<String, RunError> {
    let branch = git(worktree, &["branch", "--show-current"]).await?;

    match branch.is_empty() {
        true => Err(RunError::Git(format!(
            "{} is on no branch",
            worktree.display()
        ))),
        false => Ok(branch),
    }
}

async fn git(worktree: &Path, args: &[&str]) -> Result<String, RunError> {
    let failed = |why: &str| {
        let args = args.join(" ");

        RunError::Git(format!("git {args} in {}: {why}", worktree.display()))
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
