//! Writes to the maintainer, with a made-up `orca`.

use std::fs;
use std::path::Path;

use flow_core::channel::OrcaMail;
use flow_core::run::Status;
use flow_core::{Channel, News};
use tokio::task::JoinSet;

fn ended() -> News {
    News {
        run: "flow-12".to_owned(),
        subject: "4thlabs/flow #12".to_owned(),
        status: Status::Ended,
        last_report: None,
        worktree: None,
    }
}

#[tokio::test]
async fn sessions_join_at_the_same_time() {
    let folder = tempfile::tempdir().expect("a folder");
    let orca = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orca.sh");
    let mail = OrcaMail::new(orca, folder.path().join("maintainer"));
    let mut joins = JoinSet::new();

    for n in 0..30 {
        let (mail, terminal) = (mail.clone(), folder.path().join(n.to_string()));

        fs::create_dir(&terminal).expect("a folder");
        joins.spawn(async move { mail.join(&terminal.display().to_string()).await });
    }

    for joined in joins.join_all().await {
        joined.expect("it joins");
    }

    mail.tell(&ended()).await.expect("one of them is told");
}

#[tokio::test]
async fn the_last_session_that_joined_is_told() {
    let folder = tempfile::tempdir().expect("a folder");
    let orca = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orca.sh");
    let mail = || OrcaMail::new(&orca, folder.path().join("maintainer"));
    // The made-up `orca` takes a folder for a terminal.
    let terminal = |name: &str| {
        let path = folder.path().join(name);

        fs::create_dir_all(&path).expect("a folder");
        path.display().to_string()
    };
    let (first, second) = (terminal("first"), terminal("second"));

    let error = mail().tell(&ended()).await.expect_err("nobody");

    assert_eq!(error.to_string(), "no session has joined flow");

    mail().join(&first).await.expect("it joins");
    mail().join(&second).await.expect("it joins");
    fs::remove_file(format!("{first}/calls")).expect("the call");
    fs::remove_file(format!("{second}/calls")).expect("the call");

    // After flow stopped too: another mail, with the same file.
    mail().tell(&ended()).await.expect("it is told");

    let calls = fs::read_to_string(format!("{second}/calls")).expect("the calls");

    assert!(!Path::new(&first).join("calls").exists());
    assert!(
        calls.contains(&format!(
            "orchestration\nsend\n--from={second}\n--to={second}\n"
        )),
        "{calls}"
    );
    assert!(
        calls.contains("--body=flow-12 (4thlabs/flow #12) has ended."),
        "{calls}"
    );

    // A long one is cut in its middle, as Linux takes no argument over 128 KiB.
    let long = News {
        status: Status::Paused {
            why: "é".repeat(200_000),
        },
        ..ended()
    };

    fs::remove_file(format!("{second}/calls")).expect("the calls");
    mail().tell(&long).await.expect("it is told");

    let calls = fs::read_to_string(format!("{second}/calls")).expect("the calls");

    assert!(calls.contains("[cut here: `runs_show` gives it whole]"));
    assert!(calls.contains("This message waits for no reply."));

    // A closed terminal would take the mail, and nobody would read it.
    let closed = r#"{"result": {"terminal": {"connected": false}}}"#;

    fs::write(format!("{second}/terminal-show.json"), closed).expect("it writes");
    mail().tell(&ended()).await.expect_err("it is closed");
    mail().join(&second).await.expect_err("it is closed");
}
