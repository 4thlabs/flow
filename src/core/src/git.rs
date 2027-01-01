//! What flow asks git.

use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::timeout;

/// The longest that a call of git runs. One that fetches may be long.
const TIMEOUT: Duration = Duration::from_secs(120);

/// The longest that git makes a worktree: it writes every file of a large repository.
const ADD: Duration = Duration::from_secs(600);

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

/// The most names that [`add_worktree`] tries, the one asked and those with a number after it.
const NAMES: u32 = 100;

/// Adds a worktree of the repository at `repo` in the folder `worktrees`, from the last state of the main branch of its
/// `origin`, on a new branch that does not follow it. Both are called `name`, or `name-2`, `name-3` and on when a branch
/// or a folder has the name already. Gives its path.
pub(crate) async fn add_worktree(
    repo: &Path,
    worktrees: &Path,
    name: &str,
) -> Result<PathBuf, GitError> {
    // git reads a relative path from the repository, and flow from its own folder.
    let (repo, worktrees) = (absolute(repo)?, absolute(worktrees)?);
    let repo = repo.as_path();

    fetch(repo).await?;

    let main = origin_main(repo).await?;

    for n in 1..=NAMES {
        let name = match n {
            1 => name.to_owned(),
            n => format!("{name}-{n}"),
        };
        let path = worktrees.join(&name);
        let branch = format!("refs/heads/{name}");
        let is_taken = run(repo, &["rev-parse", "--verify", "--quiet", &branch])
            .await?
            .status
            .success();
        let is_there = tokio::fs::try_exists(&path)
            .await
            .map_err(|error| failed(repo, &["worktree", "add"], &error.to_string()))?;

        if is_taken || is_there {
            continue;
        }

        let Some(folder) = path.to_str() else {
            return Err(GitError(format!("{} is not UTF-8", path.display())));
        };

        let args = [
            "worktree",
            "add",
            "--quiet",
            "--no-track",
            "-b",
            &name,
            folder,
            &main,
        ];

        if let Err(error) = git_within(repo, &args, ADD).await {
            // A worktree cut halfway would take the name, and the next one would be `name-2`.
            if let Err(GitError(why)) = undo_add(repo, &path, &name, &main).await {
                tracing::warn!("{why}");
            }

            return Err(error);
        }

        return Ok(path);
    }

    Err(GitError(format!(
        "{} has {NAMES} branches or folders called {name} already",
        repo.display()
    )))
}

/// Removes `worktree`, a worktree that [`add_worktree`] made, and its branch when the main branch of `origin` has it. No
/// work is lost: a worktree with changes in no commit stays, and that is the error, while a branch that is not merged
/// stays, as no failure. A worktree that is gone from the disk is removed already.
pub(crate) async fn remove_worktree(worktree: &Path) -> Result<(), GitError> {
    let worktree = absolute(worktree)?;
    let worktree = worktree.as_path();
    let is_there = tokio::fs::try_exists(worktree)
        .await
        .map_err(|error| failed(worktree, &["worktree", "remove"], &error.to_string()))?;

    if !is_there {
        return Ok(());
    }

    // What origin merged since the last fetch.
    if let Err(GitError(why)) = fetch(worktree).await {
        tracing::warn!("{why}");
    }

    let common = git(
        worktree,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .await?;
    // The folder of git of the repository, where git finds it: with `--separate-git-dir`, its parent is no repository.
    let repo = PathBuf::from(common);
    let branch = branch(worktree).await.ok();
    let main = origin_main(&repo).await;
    let Some(folder) = worktree.to_str() else {
        return Err(GitError(format!("{} is not UTF-8", worktree.display())));
    };

    // Without force: git refuses a worktree whose files changed, or that has files it does not know.
    git(&repo, &["worktree", "remove", folder]).await?;

    let (Some(branch), Ok(main)) = (branch, main) else {
        return Ok(());
    };
    let is_merged = run(&repo, &["merge-base", "--is-ancestor", &branch, &main])
        .await?
        .status
        .success();

    // `-d` would ask whether the branch of the main worktree has it, which may be old.
    if is_merged && let Err(GitError(why)) = git(&repo, &["branch", "-D", &branch]).await {
        tracing::warn!("{why}");
    }

    Ok(())
}

/// The main branch of `origin` in the repository at `repo`, as `origin/main`: the one of its `HEAD`, which a clone
/// keeps, or else which origin says.
async fn origin_main(repo: &Path) -> Result<String, GitError> {
    let head = ["symbolic-ref", "--short", "refs/remotes/origin/HEAD"];

    if let Ok(main) = git(repo, &head).await {
        return Ok(main);
    }

    git(repo, &["remote", "set-head", "origin", "--auto"]).await?;
    git(repo, &head).await
}

/// Removes what a `worktree add` of `path`, on the new branch `name` from `main`, that failed made: the folder, which
/// was not there before it, and the branch while it holds no commit of its own.
async fn undo_add(repo: &Path, path: &Path, name: &str, main: &str) -> Result<(), GitError> {
    match tokio::fs::remove_dir_all(path).await {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(failed(repo, &["worktree", "add"], &error.to_string()));
        }
        _ => {}
    }

    git(repo, &["worktree", "prune"]).await?;

    let branch = format!("refs/heads/{name}");
    let is_made = run(repo, &["rev-parse", "--verify", "--quiet", &branch])
        .await?
        .status
        .success();
    let is_empty = is_made
        && run(repo, &["merge-base", "--is-ancestor", &branch, main])
            .await?
            .status
            .success();

    if is_empty {
        git(repo, &["branch", "-D", name]).await?;
    }

    Ok(())
}

/// What git prints, when it succeeds.
async fn git(worktree: &Path, args: &[&str]) -> Result<String, GitError> {
    git_within(worktree, args, TIMEOUT).await
}

/// As [`git`], within `limit`.
async fn git_within(worktree: &Path, args: &[&str], limit: Duration) -> Result<String, GitError> {
    let output = run_within(worktree, args, limit).await?;

    if !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr);

        return Err(failed(worktree, args, why.trim()));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// What git gives, whether it succeeds or not.
async fn run(worktree: &Path, args: &[&str]) -> Result<Output, GitError> {
    run_within(worktree, args, TIMEOUT).await
}

/// As [`run`], within `limit`.
async fn run_within(worktree: &Path, args: &[&str], limit: Duration) -> Result<Output, GitError> {
    let mut git = Command::new("git");

    git.arg("-C").arg(worktree).args(args).kill_on_drop(true);

    for name in CALLER {
        git.env_remove(name);
    }

    timeout(limit, git.output())
        .await
        .map_err(|_| failed(worktree, args, &format!("it did not end in {limit:?}")))?
        .map_err(|error| failed(worktree, args, &error.to_string()))
}

/// `path`, from the folder of flow when it is relative.
fn absolute(path: &Path) -> Result<PathBuf, GitError> {
    std::path::absolute(path).map_err(|error| GitError(format!("{}: {error}", path.display())))
}

fn failed(worktree: &Path, args: &[&str], why: &str) -> GitError {
    let args = args.join(" ");

    GitError(format!("git {args} in {}: {why}", worktree.display()))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use std::process::Command;

    use tempfile::TempDir;

    use super::*;

    /// A repository with a commit on `main`, its clone, and a folder for the worktrees.
    struct Place(TempDir);

    impl Place {
        fn new() -> Self {
            let place = Self(tempfile::tempdir().expect("a folder"));
            let origin = place.path("origin");

            std::fs::create_dir(&origin).expect("a folder");
            std::fs::create_dir(place.path("worktrees")).expect("a folder");
            sh(&origin, &["init", "--quiet", "--initial-branch=main"]);
            commit(&origin, "first");
            sh(place.0.path(), &["clone", "--quiet", "origin", "repo"]);
            place
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.path().join(name)
        }

        async fn add(&self, name: &str) -> PathBuf {
            let added = add_worktree(&self.path("repo"), &self.path("worktrees"), name).await;

            added.unwrap_or_else(|GitError(why)| panic!("{why}"))
        }
    }

    fn sh(folder: &Path, args: &[&str]) -> String {
        let mut git = Command::new("git");

        for name in CALLER {
            git.env_remove(name);
        }

        let output = git
            .arg("-C")
            .arg(folder)
            .args(args)
            .output()
            .expect("git runs");

        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    fn commit(folder: &Path, message: &str) {
        let name = ["-c", "user.name=x", "-c", "user.email=x@example.com"];

        sh(
            folder,
            &[
                &name[..],
                &["commit", "--quiet", "--allow-empty", "-m", message],
            ]
            .concat(),
        );
    }

    /// `path`, relative to the folder of the test.
    fn relative(path: &Path) -> PathBuf {
        let here = std::env::current_dir().expect("a folder");
        let up: PathBuf = here.components().skip(1).map(|_| "..").collect();

        up.join(path.strip_prefix("/").expect("an absolute path"))
    }

    fn has_branch(place: &Place, name: &str) -> bool {
        !sh(&place.path("repo"), &["branch", "--list", name]).is_empty()
    }

    #[tokio::test]
    async fn a_worktree_starts_from_the_last_state_of_main() {
        let place = Place::new();

        // After the clone: only a fetch knows it.
        commit(&place.path("origin"), "second");

        let worktree = place.add("flow-12").await;

        assert_eq!(worktree, place.path("worktrees").join("flow-12"));
        assert_eq!(sh(&worktree, &["branch", "--show-current"]), "flow-12");
        assert_eq!(sh(&worktree, &["log", "-1", "--format=%s"]), "second");
        // It follows no branch: a push never goes to main.
        let upstream = Command::new("git")
            .arg("-C")
            .arg(&worktree)
            .args(["rev-parse", "--abbrev-ref", "flow-12@{upstream}"])
            .output()
            .expect("git runs");

        assert!(!upstream.status.success(), "{upstream:?}");
    }

    #[tokio::test]
    async fn a_worktree_of_relative_paths_is_where_it_says() {
        let place = Place::new();
        let worktrees = relative(&place.path("worktrees"));
        let added = add_worktree(&relative(&place.path("repo")), &worktrees, "flow-12").await;
        let worktree = added.unwrap_or_else(|GitError(why)| panic!("{why}"));

        assert!(worktree.is_absolute(), "{}", worktree.display());
        assert_eq!(
            worktree.canonicalize().expect("it is there"),
            place
                .path("worktrees/flow-12")
                .canonicalize()
                .expect("it is there")
        );

        remove_worktree(&relative(&worktree))
            .await
            .expect("it is removed");
        assert!(!place.path("worktrees/flow-12").exists());
    }

    #[tokio::test]
    async fn a_worktree_of_a_repository_with_its_git_apart_is_removed() {
        let place = Place::new();
        let separate = place.path("separate.git");

        sh(
            place.0.path(),
            &[
                "clone",
                "--quiet",
                "--separate-git-dir",
                separate.to_str().expect("UTF-8"),
                "origin",
                "apart",
            ],
        );

        let added = add_worktree(&place.path("apart"), &place.path("worktrees"), "flow-12").await;
        let worktree = added.unwrap_or_else(|GitError(why)| panic!("{why}"));

        remove_worktree(&worktree).await.expect("it is removed");
        assert!(!worktree.exists());
        // Merged: its branch goes too.
        assert!(sh(&place.path("apart"), &["branch", "--list", "flow-12"]).is_empty());
    }

    #[tokio::test]
    async fn a_worktree_that_git_made_halfway_leaves_nothing() {
        let place = Place::new();
        let hook = place.path("repo/.git/hooks/post-checkout");

        // It fails once git has made the folder and the branch.
        std::fs::write(&hook, "#!/bin/sh\nexit 1\n").expect("it writes");
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755))
            .expect("it is a program");
        // Its own hooks, whatever the settings of git of the machine say.
        let hooks = place.path("repo/.git/hooks");

        sh(
            &place.path("repo"),
            &["config", "core.hooksPath", hooks.to_str().expect("UTF-8")],
        );

        let added = add_worktree(&place.path("repo"), &place.path("worktrees"), "flow-12").await;

        added.expect_err("its hook fails");
        assert!(!place.path("worktrees/flow-12").exists());
        assert!(!has_branch(&place, "flow-12"));

        // The name is free again.
        std::fs::remove_file(&hook).expect("it is removed");
        assert_eq!(
            place.add("flow-12").await,
            place.path("worktrees").join("flow-12")
        );
    }

    #[tokio::test]
    async fn a_name_that_is_taken_has_a_number() {
        let place = Place::new();

        place.add("flow-12").await;
        std::fs::create_dir(place.path("worktrees").join("flow-12-2")).expect("a folder");

        let worktree = place.add("flow-12").await;

        assert_eq!(worktree, place.path("worktrees").join("flow-12-3"));
        assert_eq!(sh(&worktree, &["branch", "--show-current"]), "flow-12-3");
    }

    #[tokio::test]
    async fn a_worktree_is_removed_with_no_work_lost() {
        let place = Place::new();

        // Merged: both go.
        let merged = place.add("merged").await;

        remove_worktree(&merged).await.expect("it is removed");
        assert!(!merged.exists());
        assert!(!has_branch(&place, "merged"));

        // A commit that main does not have: its branch stays.
        let ahead = place.add("ahead").await;

        commit(&ahead, "work");
        remove_worktree(&ahead).await.expect("it is removed");
        assert!(!ahead.exists());
        assert!(has_branch(&place, "ahead"));

        // Changes in no commit: it stays, with its branch.
        let dirty = place.add("dirty").await;

        std::fs::write(dirty.join("new.txt"), "work").expect("it writes");
        remove_worktree(&dirty).await.expect_err("it has changes");
        assert!(dirty.join("new.txt").exists());
        assert!(has_branch(&place, "dirty"));

        // Gone from the disk.
        remove_worktree(&place.path("worktrees").join("gone"))
            .await
            .expect("it is gone");
    }
}
