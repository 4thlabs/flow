//! What git says of a worktree.

use std::path::Path;

use tokio::process::Command;

use super::RunError;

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
    let output = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(args)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| failed(&error.to_string()))?;

    if !output.status.success() {
        return Err(failed(String::from_utf8_lossy(&output.stderr).trim()));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
