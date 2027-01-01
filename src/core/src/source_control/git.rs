//! [`Git`], the source control that flow knows.

use std::path::Path;

use super::{SourceControl, SourceError, UpToDate};
use crate::git::{self, GitError, Ran, failed, run};
use crate::tail::tail;

/// git, whose remote is `origin`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Git;

/// The most that flow reads of what a call of git prints here. Past it, git is stopped, and a rebase or a push would be
/// cut halfway: none prints as much, even for many files.
const PRINTED: usize = 8 * 1024 * 1024;

impl SourceControl for Git {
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
        let remote = remote.trim();

        // git names the remote by its URL when it does not reach it, or is refused.
        let (base, pushed) = share(worktree, &branch)
            .await
            .map_err(|error| match error {
                SourceError::Refused(why) => SourceError::Refused(without_url(&why, remote)),
                SourceError::NoAnswer(why) => SourceError::NoAnswer(without_url(&why, remote)),
            })?;

        Ok(UpToDate {
            remote: remote.to_owned(),
            branch,
            base,
            pushed,
        })
    }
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

/// `text` with `origin` in place of `remote`, when it is a URL: as it is, with no user and no password, or with no path,
/// as git writes it. The path of a folder stays: it says nothing that a worktree does not.
fn without_url(text: &str, remote: &str) -> String {
    let (scheme, rest) = match remote.split_once("://") {
        Some((scheme, rest)) => (format!("{scheme}://"), rest),
        None if remote.contains('@') => (String::new(), remote),
        None => return text.to_owned(),
    };
    let end = rest.find('/').unwrap_or(rest.len());
    let host = rest[..end].rfind('@').map_or(0, |at| at + 1);
    let bare = format!("{scheme}{}", &rest[host..]);

    let text = text.replace(remote, "origin").replace(&bare, "origin");

    // git asks for the password of a user with no path, and the user may be a token.
    match !scheme.is_empty() && host > 0 {
        true => text.replace(&format!("{scheme}{}", &rest[..end]), "origin"),
        false => text,
    }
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
/// rebase on its standard output.
fn message(ran: &Ran) -> String {
    let printed = String::from_utf8_lossy(&ran.read.bytes);

    tail(format!("{}\n{}", printed.trim(), ran.why).trim()).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_has_no_url_of_the_remote() {
        for (remote, said) in [
            (
                "https://x:secret@example.com/o/r.git",
                "fatal: unable to access 'https://x:secret@example.com/o/r.git/': no route",
            ),
            (
                "https://x:secret@example.com/o/r.git",
                "fatal: unable to access 'https://example.com/o/r.git/': no route",
            ),
            (
                "git@example.com:o/r.git",
                "fatal: unable to access 'example.com:o/r.git/': no route",
            ),
        ] {
            assert_eq!(
                without_url(said, remote),
                "fatal: unable to access 'origin/': no route",
                "{remote}"
            );
        }

        assert_eq!(
            without_url(
                "fatal: could not read Password for 'https://secret@example.com': terminal prompts disabled",
                "https://secret@example.com/o/r.git"
            ),
            "fatal: could not read Password for 'origin': terminal prompts disabled"
        );
        assert_eq!(
            without_url("To /tmp/o: rejected", "/tmp/o"),
            "To /tmp/o: rejected"
        );
    }
}
