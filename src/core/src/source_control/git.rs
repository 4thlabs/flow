//! [`Git`], the source control of git alone.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use flow_api::Changes;

use super::{SourceControl, SourceError, UpToDate};
use crate::changes::{self, ChangesError};
use crate::git::{self, GitError, Ran, failed, run};
use crate::tail::tail;

/// git, whose remote is `origin`. The default one knows no repository: it makes no worktree, and does the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Git {
    /// The folder of the worktrees that it makes.
    worktrees: PathBuf,
    /// The clone of each repository, by its name on the forge.
    repos: BTreeMap<String, PathBuf>,
}

/// The most that flow reads of what a call of git prints here. Past it, git is stopped, and a rebase or a push would be
/// cut halfway: none prints as much, even for many files.
const PRINTED: usize = 8 * 1024 * 1024;

impl Git {
    /// Makes each worktree in `<worktrees>/<the folder of the clone>/`, from the clone that `repos` gives for the name of
    /// its repository, such as `4thlabs/flow`.
    pub fn new(worktrees: impl Into<PathBuf>, repos: BTreeMap<String, PathBuf>) -> Self {
        Self {
            worktrees: worktrees.into(),
            repos,
        }
    }

    /// The clone of `repo`, whose name has no case, as on a forge.
    fn clone_of(&self, repo: &str) -> Result<PathBuf, SourceError> {
        let mut repos = self.repos.iter();
        let found = repos.find(|(name, _)| name.eq_ignore_ascii_case(repo));
        let (_, clone) = found.ok_or_else(|| {
            SourceError::Refused(format!("flow has no clone of the repository {repo}"))
        })?;

        absolute(clone)
    }
}

impl SourceControl for Git {
    async fn make_worktree(&self, repo: &str, name: &str) -> Result<PathBuf, SourceError> {
        let clone = self.clone_of(repo)?;
        let folder = clone.file_name().unwrap_or_default();
        let worktree = absolute(&self.worktrees)?.join(folder).join(name);
        let from = format!("origin/{}", last_state(&clone).await?);
        let args = [
            "worktree",
            "add",
            "--quiet",
            "--no-track",
            "-b",
            name,
            text(&worktree)?,
            &from,
        ];

        ask(&clone, &args, SourceError::Refused).await?;
        Ok(worktree)
    }

    async fn remove_worktree(&self, worktree: &Path) -> Result<(), SourceError> {
        let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        // Where git runs once the worktree is gone.
        let repository = ask(worktree, &args, SourceError::Refused).await?;
        let repository = Path::new(repository.trim_end_matches('\n'));
        // With the setting `status.showUntrackedFiles` at `no`, git would remove a new file with the worktree, and say
        // nothing.
        let args = [
            "-c",
            "status.showUntrackedFiles=normal",
            "worktree",
            "remove",
            text(worktree)?,
        ];

        ask(repository, &args, SourceError::Refused).await?;

        // The branch has the name of the folder, as `make_worktree` gives one name to both. An agent may have checked out
        // another one, which is not flow's to remove.
        let name = worktree.file_name().unwrap_or_default().to_string_lossy();

        if let Err(why) = remove_merged(repository, &name).await {
            tracing::warn!("the branch {name} stays: {why}");
        }

        Ok(())
    }

    async fn changes(&self, worktree: &Path) -> Result<Changes, ChangesError> {
        changes::read(worktree).await
    }

    async fn bring_up_to_date(&self, worktree: &Path) -> Result<UpToDate, SourceError> {
        // An agent may have left the worktree in the middle of a rebase, which is then on no branch.
        let branch = git::branch(worktree)
            .await
            .map_err(|GitError(why)| SourceError::Refused(why))?;
        let remote = ask(
            worktree,
            &["remote", "get-url", "origin"],
            SourceError::Refused,
        )
        .await?;
        let (base, pushed) = share(worktree, &branch).await?;

        Ok(UpToDate {
            remote: remote.trim().to_owned(),
            branch,
            base,
            pushed,
        })
    }
}

/// Removes `branch` when the last state of the default branch of `origin` has all its work.
async fn remove_merged(repository: &Path, branch: &str) -> Result<(), SourceError> {
    let base = format!("origin/{}", last_state(repository).await?);
    let full = format!("refs/heads/{branch}");
    let args = ["merge-base", "--is-ancestor", &full, &base];
    let ran = call(repository, &args)
        .await
        .map_err(|GitError(why)| SourceError::NoAnswer(why))?;

    match ran.status.code() {
        // `-d` would compare it with the `HEAD` of the clone, which may be old.
        Some(0) => ask(repository, &["branch", "-D", branch], SourceError::Refused)
            .await
            .map(drop),
        // It is not merged.
        Some(1) => Ok(()),
        _ => {
            let GitError(why) = failed(repository, &args, &message(&ran));

            Err(SourceError::Refused(why))
        }
    }
}

/// The default branch of `origin`, whose last state the repository at `folder` then has.
async fn last_state(folder: &Path) -> Result<String, SourceError> {
    let base = default_branch(folder).await?;

    fetch(folder).await?;
    Ok(base)
}

/// Gets the last state of the branches of `origin` in the repository at `folder`.
pub(super) async fn fetch(folder: &Path) -> Result<(), SourceError> {
    let args = ["fetch", "--quiet", "origin"];

    ask(folder, &args, SourceError::NoAnswer).await.map(drop)
}

/// `path` from the root, as git runs in another folder than flow.
fn absolute(path: &Path) -> Result<PathBuf, SourceError> {
    std::path::absolute(path)
        .map_err(|error| SourceError::Refused(format!("{}: {error}", path.display())))
}

/// `path` as an argument of git.
fn text(path: &Path) -> Result<&str, SourceError> {
    path.to_str()
        .ok_or_else(|| SourceError::Refused(format!("{} is not UTF-8", path.display())))
}

/// Puts `branch` on the last state of the default branch of `origin`, and pushes it. Gives the default branch, and
/// whether something was pushed.
async fn share(worktree: &Path, branch: &str) -> Result<(String, bool), SourceError> {
    let base = default_branch(worktree).await?;

    if branch == base {
        return Err(SourceError::Refused(format!(
            "{} is on `{base}`, the default branch of origin, which flow never pushes: the work needs a branch of \
             its own",
            worktree.display()
        )));
    }

    // A forge may delete the branch once it is merged: what the clone keeps of it would have the next push refused.
    let fetch = ["fetch", "--quiet", "--prune", "origin"];

    ask(worktree, &fetch, SourceError::NoAnswer).await?;
    refuse_merges(worktree, &base).await?;
    rebase(worktree, &base).await?;

    let pushed = push(worktree, branch).await?;

    Ok((base, pushed))
}

/// The default branch of `origin`, which origin says: what a clone keeps of it may be old.
async fn default_branch(worktree: &Path) -> Result<String, SourceError> {
    let args = ["ls-remote", "--symref", "origin", "HEAD"];
    let said = ask(worktree, &args, SourceError::NoAnswer).await?;
    let base = said.lines().find_map(|line| {
        line.strip_prefix("ref: refs/heads/")?
            .strip_suffix("\tHEAD")
    });

    base.map(str::to_owned).ok_or_else(|| {
        let GitError(why) = failed(worktree, &args, "origin has no default branch");

        SourceError::Refused(why)
    })
}

/// Refuses a branch with a merge commit that `base` does not have: a rebase drops it, with the work that it holds, such
/// as how a conflict was resolved.
async fn refuse_merges(worktree: &Path, base: &str) -> Result<(), SourceError> {
    let range = format!("origin/{base}..HEAD");
    let args = ["rev-list", "--merges", &range];
    let merges = ask(worktree, &args, SourceError::Refused).await?;

    match merges.is_empty() {
        true => Ok(()),
        false => Err(SourceError::Refused(format!(
            "the branch has merge commits, which a rebase drops with the work that they hold:\n{merges}\nPut its work \
             on `origin/{base}` with a rebase, with no merge commit."
        ))),
    }
}

/// Puts the work on `base`, as `origin` has it. One that fails is aborted.
async fn rebase(worktree: &Path, base: &str) -> Result<(), SourceError> {
    let onto = format!("origin/{base}");
    // With the setting `rebase.autoStash`, git would set aside what is in no commit, and succeed even when it does not
    // apply again.
    let args = ["rebase", "--no-autostash", &onto];
    let GitError(why) = match call(worktree, &args).await {
        Ok(output) if output.status.success() => return Ok(()),
        Ok(output) => failed(worktree, &args, &message(&output)),
        Err(error) => error,
    };

    // It fails when no rebase began, as with changes in no commit: what counts is that the worktree is on its branch.
    let _ = call(worktree, &["rebase", "--abort"]).await;

    let left = match git::branch(worktree).await {
        Ok(_) => "No rebase is under way: the branch is as it was before this one.".to_owned(),
        Err(GitError(why)) => format!("The rebase could not be aborted: {why}"),
    };

    Err(SourceError::Refused(format!("{why}\n\n{left}")))
}

/// Pushes `branch`, unless `origin` has it as it is. Work that someone else pushed on it is never lost: git refuses.
async fn push(worktree: &Path, branch: &str) -> Result<bool, SourceError> {
    let theirs = pushed(worktree, branch).await?;
    let ours = ask(worktree, &["rev-parse", "HEAD"], SourceError::Refused).await?;

    if theirs.as_ref() == Some(&ours) {
        return Ok(false);
    }

    let args = [
        "push",
        "--force-with-lease",
        "--force-if-includes",
        "origin",
        branch,
    ];
    let output = call(worktree, &args)
        .await
        .map_err(|GitError(why)| SourceError::NoAnswer(why))?;

    if output.status.success() {
        // Else each look would push again, and take it for something new.
        return match pushed(worktree, branch).await? {
            Some(_) => Ok(true),
            None => Err(SourceError::Refused(format!(
                "git keeps nothing of `{branch}` on origin, as this clone does not fetch every branch: \
                 `git remote set-branches origin '*'` mends it"
            ))),
        };
    }

    let GitError(why) = failed(worktree, &args, &message(&output));

    // 1 is a push that was rejected, and 128 a remote that git cannot reach.
    Err(match output.status.code() {
        Some(1) => SourceError::Refused(why),
        _ => SourceError::NoAnswer(why),
    })
}

/// The commit of `branch` on `origin`, as the clone knows it, and a line feed. `None` when it knows none.
async fn pushed(worktree: &Path, branch: &str) -> Result<Option<String>, SourceError> {
    let tracking = format!("refs/remotes/origin/{branch}");
    let output = call(worktree, &["rev-parse", "--verify", "--quiet", &tracking])
        .await
        .map_err(|GitError(why)| SourceError::NoAnswer(why))?;

    Ok(output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.read.bytes).into_owned()))
}

/// What git prints, as it is, or what `error` makes of its message when it fails.
async fn ask(
    worktree: &Path,
    args: &[&str],
    error: fn(String) -> SourceError,
) -> Result<String, SourceError> {
    let output = call(worktree, args)
        .await
        .map_err(|GitError(why)| SourceError::NoAnswer(why))?;

    if !output.status.success() {
        let GitError(why) = failed(worktree, args, &message(&output));

        return Err(error(why));
    }

    Ok(String::from_utf8_lossy(&output.read.bytes).into_owned())
}

/// What a call of git gives, whether it succeeds or not. One that printed more than flow reads was stopped: it is an
/// error, whatever it did.
async fn call(worktree: &Path, args: &[&str]) -> Result<Ran, GitError> {
    let ran = run(worktree, args, PRINTED).await?;

    match ran.read.cut {
        true => Err(failed(
            worktree,
            args,
            &format!("it printed more than {PRINTED} bytes"),
        )),
        false => Ok(ran),
    }
}

/// The end of what git printed, then of what [`run`] kept of its errors, the first ones: it tells the conflicts of a
/// rebase on its standard output. All that git says in an error of this module comes from here.
fn message(ran: &Ran) -> String {
    let printed = String::from_utf8_lossy(&ran.read.bytes);
    // Before the cut, which may fall between a scheme and the password after it.
    let said = without_passwords(&format!("{}\n{}", printed.trim(), ran.why));

    tail(said.trim()).to_owned()
}

/// `text` with no user and no password in its URLs: git repeats the URL of a remote, and the user may be a token.
pub(super) fn without_passwords(text: &str) -> String {
    let mut parts = text.split("://");
    let mut kept = parts.next().unwrap_or_default().to_owned();

    for part in parts {
        let is_end = |found: char| found.is_whitespace() || matches!(found, '/' | '\'' | '"' | '`');
        let end = part.find(is_end).unwrap_or(part.len());
        let host = part[..end].rfind('@').map_or(0, |at| at + 1);

        kept.push_str("://");
        kept.push_str(&part[host..]);
    }

    kept
}

#[cfg(test)]
mod tests {
    use std::process::ExitStatus;

    use super::*;

    #[test]
    fn a_url_has_no_user_and_no_password() {
        for (said, expected) in [
            (
                "could not read Password for 'https://secret@example.com': terminal prompts disabled",
                "could not read Password for 'https://example.com': terminal prompts disabled",
            ),
            (
                "unable to access 'https://x:secret@example.com/o/r.git/': no route",
                "unable to access 'https://example.com/o/r.git/': no route",
            ),
            // The last `@` ends the password.
            (
                "To https://x:sec@ret@example.com/o/r",
                "To https://example.com/o/r",
            ),
            (
                "ssh://git@example.com/o/r.git then https://secret@example.com",
                "ssh://example.com/o/r.git then https://example.com",
            ),
            (
                "https://example.com/o/r@v1 and https://example.com me@example.com",
                "https://example.com/o/r@v1 and https://example.com me@example.com",
            ),
            (
                "git@example.com:o/r.git: by me <me@example.com>",
                "git@example.com:o/r.git: by me <me@example.com>",
            ),
        ] {
            assert_eq!(without_passwords(said), expected);
        }
    }

    /// The end of a text that is too long may begin in the middle of a URL.
    #[test]
    fn a_message_that_is_cut_in_a_url_has_no_password() {
        let secret = "secret".repeat(2000);
        let ran = Ran {
            read: git::Read::default(),
            status: ExitStatus::default(),
            why: format!("unable to access 'https://{secret}@example.com/o/r.git/': no route"),
        };

        // The cut, alone, leaves the end of the password.
        assert!(tail(&ran.why).contains("secret@") && !tail(&ran.why).contains("://"));
        assert_eq!(
            message(&ran),
            "unable to access 'https://example.com/o/r.git/': no route"
        );
    }
}
