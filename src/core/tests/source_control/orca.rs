//! [`OrcaWorktrees`], with an `orca` made for the tests.

use flow_core::OrcaWorktrees;

use super::*;

/// The `orca` of the tests, in a folder, where it reads its answers and writes its calls.
fn orca_in(folder: &Path) -> OrcaWorktrees {
    let program = folder.join("orca");

    std::os::unix::fs::symlink(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orca.sh"),
        &program,
    )
    .expect("a link");
    OrcaWorktrees::new(program)
}

#[tokio::test]
async fn a_worktree_is_made_from_the_last_main() {
    let place = Place::new();
    let orca = orca_in(place.0.path());

    place.move_base("other.txt", "second");

    let setup = |project: &str, host: &str, at: &str| {
        format!(
            r#"{{"projectId": "{project}", "hostId": "{host}", "repoId": "{at}", "path": "{}"}}"#,
            place.path(at).display()
        )
    };
    let setups = [
        setup("github:4thlabs/other", "local", "other"),
        setup("github:4thlabs/flow", "ssh:x", "far"),
        setup("github:4thlabs/Flow", "local", "repo"),
        // On another forge than GitHub, the id has its host too.
        setup("git:forge.example.com/not4thlabs/flow", "local", "other"),
        setup("github:4thlabs/twice", "local", "repo"),
        setup("github:4thlabs/twice", "local", "other"),
    ];

    for (file, answer) in [
        (
            "project-setups.json",
            format!(r#"{{"result": {{"setups": [{}]}}}}"#, setups.join(",")),
        ),
        (
            "worktree-create.json",
            r#"{"result": {"worktree": {"path": "/w/flow-12"}}}"#.to_owned(),
        ),
    ] {
        fs::write(place.path(file), answer).expect("it writes");
    }

    let made = orca.make_worktree("4thlabs/flow", "flow-12").await;

    assert_eq!(made, Ok("/w/flow-12".into()));
    assert_eq!(
        git(&place.path("repo"), &["rev-parse", "origin/main"]),
        git(&place.path("origin"), &["rev-parse", "main"])
    );

    let calls = fs::read_to_string(place.path("calls")).expect("the calls");

    assert!(
        calls.contains(
            "worktree\ncreate\n--repo=id:repo\n--name=flow-12\n--branch=flow-12\n--no-parent\n"
        ),
        "{calls}"
    );

    let made = orca.make_worktree("not4thlabs/flow", "x").await;

    made.expect("it is made");

    for (repo, count) in [("4thlabs/none", 0), ("4thlabs/twice", 2)] {
        let error = orca.make_worktree(repo, "x").await.expect_err(repo);

        assert!(
            error
                .to_string()
                .contains(&format!("{count} repositories {repo}")),
            "{error}"
        );
    }

    // What Orca says is told, but for the password of a URL.
    fs::write(
        place.path("worktree-create.json"),
        r#"{"error": {"code": "runtime_error", "message": "no https://x:secret@example.com/o/r"}}"#,
    )
    .expect("it writes");

    let made = orca.make_worktree("4thlabs/flow", "flow-12").await;
    let why = "the runner refused: runtime_error: no https://example.com/o/r".to_owned();

    assert_eq!(made, Err(SourceError::Refused(why)));
}

#[tokio::test]
async fn a_worktree_with_changes_stays() {
    let place = Place::new();
    let orca = orca_in(place.0.path());
    let work = place.path("work");
    let removed = async |answer: &str| {
        fs::write(work.join("worktree-rm.json"), answer).expect("it writes");
        orca.remove_worktree(&work).await
    };

    assert_eq!(removed(r#"{"result": {"removed": true}}"#).await, Ok(()));

    let calls = fs::read_to_string(work.join("calls")).expect("the calls");

    assert_eq!(
        calls,
        format!(
            "worktree\nrm\n--worktree=path:{}\n--delete-branch\n--json\n",
            work.display()
        )
    );

    // Orca no longer knows it, and its folder is there.
    removed(r#"{"error": {"code": "selector_not_found"}}"#)
        .await
        .expect_err("it is there");
    removed(r#"{"error": {"code": "runtime_error", "message": "?? x"}}"#)
        .await
        .expect_err("it has a change");

    // Once it is gone, nothing is in it.
    fs::remove_dir_all(&work).expect("it is there");
    assert_eq!(orca.remove_worktree(&work).await, Ok(()));
}
