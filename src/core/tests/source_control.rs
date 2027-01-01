//! [`Git`] on real repositories.

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use flow_core::source_control::{Git, SourceControl as _, SourceError, UpToDate};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

/// A bare `origin`, its clone `repo`, the worktree `work` of the clone on the branch `work`, and the clone `other` of
/// someone else.
struct Place(TempDir);

impl Place {
    fn new() -> Self {
        let place = Self(tempfile::tempdir().expect("a folder"));
        let root = place.0.path();

        git(
            root,
            &[
                "init",
                "--quiet",
                "--bare",
                "--initial-branch=main",
                "origin",
            ],
        );

        for name in ["other", "repo"] {
            git(root, &["clone", "--quiet", "origin", name]);

            for (key, value) in [
                ("user.name", "x"),
                ("user.email", "x@example.com"),
                ("commit.gpgsign", "false"),
            ] {
                git(&place.path(name), &["config", key, value]);
            }

            if name == "other" {
                place.commit("other", "shared.txt", "first");
                git(
                    &place.path("other"),
                    &["push", "--quiet", "origin", "HEAD:main"],
                );
            }
        }

        git(
            &place.path("repo"),
            &["worktree", "add", "--quiet", "-b", "work", "../work"],
        );
        place
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    /// Writes `text` in `file`, in a commit.
    fn commit(&self, folder: &str, file: &str, text: &str) {
        let folder = self.path(folder);

        fs::write(folder.join(file), text).expect("it writes");
        git(&folder, &["add", file]);
        git(&folder, &["commit", "--quiet", "--message", text]);
    }

    /// Someone else's commit on main.
    fn move_base(&self, file: &str, text: &str) {
        self.commit("other", file, text);
        git(
            &self.path("other"),
            &["push", "--quiet", "origin", "HEAD:main"],
        );
    }

    async fn bring(&self) -> Result<UpToDate, SourceError> {
        Git.bring_up_to_date(&self.path("work")).await
    }

    async fn refusal(&self) -> String {
        match self.bring().await {
            Err(SourceError::Refused(why)) => why,
            other => panic!("{other:?}"),
        }
    }

    fn up_to_date(&self, pushed: bool) -> UpToDate {
        UpToDate {
            remote: self.path("origin").display().to_string(),
            branch: "work".to_owned(),
            base: "main".to_owned(),
            pushed,
        }
    }

    fn pushed(&self) -> String {
        git(&self.path("origin"), &["rev-parse", "work"])
    }

    fn head(&self) -> String {
        git(&self.path("work"), &["rev-parse", "HEAD"])
    }

    /// Asserts that the worktree is on its branch, at `head`, with no change and no rebase under way.
    fn assert_is_as_before(&self, head: &str) {
        let status = git(&self.path("work"), &["status"]);

        assert_eq!(self.head(), head);
        assert!(
            status.starts_with("On branch work") && status.contains("nothing to commit"),
            "{status}"
        );
    }
}

fn git(folder: &Path, args: &[&str]) -> String {
    let mut git = Command::new("git");

    // Set in a hook, they would send the commits of the tests to its repository.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        git.env_remove(name);
    }

    let output = git
        .arg("-C")
        .arg(folder)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .expect("git runs");

    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[tokio::test]
async fn a_new_branch_is_pushed_once() {
    let place = Place::new();

    place.commit("work", "work.txt", "work");

    assert_eq!(place.bring().await, Ok(place.up_to_date(true)));
    assert_eq!(place.pushed(), place.head());
    // Nothing is left to push.
    assert_eq!(place.bring().await, Ok(place.up_to_date(false)));
}

#[tokio::test]
async fn a_branch_follows_its_base() {
    let place = Place::new();

    place.commit("work", "work.txt", "work");
    place.bring().await.expect("it is pushed");
    place.move_base("other.txt", "second");

    assert_eq!(place.bring().await, Ok(place.up_to_date(true)));
    assert_eq!(place.pushed(), place.head());
    assert_eq!(
        git(&place.path("origin"), &["log", "--format=%s", "work"]),
        "work\nsecond\nfirst"
    );
}

#[tokio::test]
async fn a_conflict_leaves_the_worktree_as_it_was() {
    let place = Place::new();

    place.commit("work", "shared.txt", "ours");
    place.move_base("shared.txt", "theirs");

    let head = place.head();
    let why = place.refusal().await;

    assert!(
        // What git prints, then what it says on its errors.
        why.contains("CONFLICT") && why.contains("shared.txt") && why.contains("could not apply"),
        "{why}"
    );
    assert!(why.contains("No rebase is under way"), "{why}");
    place.assert_is_as_before(&head);
}

#[tokio::test]
async fn a_change_in_no_commit_is_refused_and_kept() {
    // Whatever the user set for their own rebases.
    for autostash in ["false", "true"] {
        let place = Place::new();

        git(
            &place.path("repo"),
            &["config", "rebase.autoStash", autostash],
        );
        place.commit("work", "work.txt", "work");
        place.move_base("other.txt", "second");
        fs::write(place.path("work/work.txt"), "changed").expect("it writes");

        let why = place.refusal().await;

        assert!(
            why.contains("git rebase --no-autostash origin/main"),
            "{why}"
        );
        assert_eq!(
            fs::read_to_string(place.path("work/work.txt")).expect("it is there"),
            "changed"
        );
    }
}

#[tokio::test]
async fn the_work_of_someone_else_on_the_branch_is_not_lost() {
    let place = Place::new();

    place.commit("work", "work.txt", "work");
    place.bring().await.expect("it is pushed");

    let other = place.path("other");

    git(&other, &["fetch", "--quiet", "origin"]);
    git(&other, &["checkout", "--quiet", "work"]);
    place.commit("other", "theirs.txt", "theirs");
    git(&other, &["push", "--quiet", "origin", "work"]);

    let theirs = place.pushed();

    place.commit("work", "more.txt", "more");

    let why = place.refusal().await;

    assert!(why.contains("rejected"), "{why}");
    assert_eq!(place.pushed(), theirs);
}

#[tokio::test]
async fn a_push_that_the_remote_refuses_says_why() {
    let place = Place::new();
    let hook = place.path("origin/hooks/pre-receive");

    fs::create_dir_all(place.path("origin/hooks")).expect("a folder");
    fs::write(&hook, "#!/bin/sh\necho 'not today' >&2\nexit 1\n").expect("it writes");
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("it is a program");
    // Its own hooks, whatever the settings of git of the machine say.
    git(
        &place.path("origin"),
        &["config", "core.hooksPath", "hooks"],
    );
    place.commit("work", "work.txt", "work");

    let head = place.head();
    let why = place.refusal().await;

    assert!(why.contains("not today"), "{why}");
    place.assert_is_as_before(&head);
}

#[tokio::test]
async fn a_remote_that_cannot_be_reached_is_no_answer() {
    let place = Place::new();
    let gone = place.path("gone").display().to_string();

    place.commit("work", "work.txt", "work");

    // It goes between the fetch and the push.
    git(
        &place.path("repo"),
        &["remote", "set-url", "--push", "origin", &gone],
    );

    let pushed = place.bring().await;

    assert!(
        matches!(pushed, Err(SourceError::NoAnswer(_))),
        "{pushed:?}"
    );

    git(&place.path("repo"), &["remote", "set-url", "origin", &gone]);

    let asked = place.bring().await;

    assert!(matches!(asked, Err(SourceError::NoAnswer(_))), "{asked:?}");
}

#[tokio::test]
async fn a_worktree_on_no_branch_or_on_the_default_one_is_refused() {
    let place = Place::new();

    git(&place.path("work"), &["checkout", "--quiet", "--detach"]);
    assert!(place.refusal().await.contains("on no branch"));

    place.commit("repo", "work.txt", "work");

    let on_main = Git.bring_up_to_date(&place.path("repo")).await;

    assert!(
        matches!(&on_main, Err(SourceError::Refused(why)) if why.contains("`main`")),
        "{on_main:?}"
    );
    // Nothing went to main.
    assert_eq!(
        git(&place.path("origin"), &["log", "--format=%s", "main"]),
        "first"
    );
}

/// A rebase drops a merge commit: the agent does it, and nothing of its work is lost.
#[tokio::test]
async fn a_merge_commit_is_refused() {
    let advice = "Put its work on `origin/main` with a rebase, with no merge commit.";

    // What the merge needed is in its commit alone.
    let place = Place::new();
    let work = place.path("work");

    place.commit("work", "work.txt", "work");
    place.move_base("other.txt", "second");
    git(&work, &["fetch", "--quiet", "origin"]);
    git(
        &work,
        &["merge", "--quiet", "--no-commit", "--no-ff", "origin/main"],
    );
    place.commit("work", "adapted.txt", "adapted");

    let head = place.head();

    assert!(place.refusal().await.contains(advice));
    place.assert_is_as_before(&head);
    assert!(work.join("adapted.txt").exists());

    // So is how a conflict was resolved.
    let place = Place::new();
    let work = place.path("work");

    place.commit("work", "shared.txt", "ours");
    place.move_base("shared.txt", "theirs");
    git(&work, &["fetch", "--quiet", "origin"]);
    git(
        &work,
        &[
            "merge",
            "--quiet",
            "--no-commit",
            "--strategy=ours",
            "origin/main",
        ],
    );
    place.commit("work", "shared.txt", "both");

    let head = place.head();

    assert!(place.refusal().await.contains(advice));
    place.assert_is_as_before(&head);

    // A merge of the default branch is not one of the work.
    let place = Place::new();
    let other = place.path("other");

    place.commit("work", "work.txt", "work");
    git(&other, &["checkout", "--quiet", "-b", "side"]);
    place.commit("other", "side.txt", "side");
    git(&other, &["checkout", "--quiet", "main"]);
    git(&other, &["merge", "--quiet", "--no-ff", "side"]);
    git(&other, &["push", "--quiet", "origin", "HEAD:main"]);
    assert_eq!(place.bring().await, Ok(place.up_to_date(true)));
}

#[tokio::test]
async fn a_branch_that_origin_deleted_is_pushed_again() {
    let place = Place::new();

    place.commit("work", "work.txt", "work");
    assert_eq!(place.bring().await, Ok(place.up_to_date(true)));

    // As a forge does once the pull request is merged.
    let origin = place.path("origin");

    git(
        &origin,
        &["update-ref", "refs/heads/main", "refs/heads/work"],
    );
    git(&origin, &["branch", "--quiet", "-D", "work"]);
    place.commit("work", "more.txt", "more");
    assert_eq!(place.bring().await, Ok(place.up_to_date(true)));
    assert_eq!(place.pushed(), place.head());
}

/// As `git clone --single-branch` and `--depth 1` make it: git keeps nothing of what it pushed there.
#[tokio::test]
async fn a_clone_that_fetches_one_branch_only_is_refused_until_it_fetches_them_all() {
    let place = Place::new();
    let work = place.path("work");

    git(
        &work,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/main:refs/remotes/origin/main",
        ],
    );
    place.commit("work", "work.txt", "work");

    let why = place.refusal().await;

    assert!(
        why.contains("`git remote set-branches origin '*'` mends it"),
        "{why}"
    );

    git(&work, &["remote", "set-branches", "origin", "*"]);
    assert_eq!(place.bring().await, Ok(place.up_to_date(false)));
    assert_eq!(place.pushed(), place.head());

    git(
        &work,
        &["commit", "--quiet", "--amend", "--message", "mended"],
    );
    assert_eq!(place.bring().await, Ok(place.up_to_date(true)));
    assert_eq!(place.pushed(), place.head());
}

/// git repeats the user of a URL when it has no password for it, also of a URL to push that is not the one to fetch.
#[tokio::test]
async fn a_token_in_a_url_is_in_no_message() {
    const ANSWER: &[u8] = b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\n\
        Content-Length: 0\r\nConnection: close\r\n\r\n";

    let place = Place::new();
    let server = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = server.local_addr().expect("an address");

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = server.accept().await {
            let _ = stream.read(&mut [0; 8192]).await;
            let _ = stream.write_all(ANSWER).await;
        }
    });

    let url = format!("http://a-made-up-token@{address}/o/r.git");

    git(
        &place.path("repo"),
        &["remote", "set-url", "--push", "origin", &url],
    );
    place.commit("work", "work.txt", "work");

    let Err(SourceError::NoAnswer(why)) = place.bring().await else {
        panic!("the server takes nothing");
    };

    assert!(!why.contains("a-made-up-token"), "{why}");
    assert!(why.contains(&format!("'http://{address}'")), "{why}");
}
