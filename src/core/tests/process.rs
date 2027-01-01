//! The process runner, with a made-up Claude that speaks its lines: `tests/fixtures/claude.sh`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::time::Duration;

use flow_core::Runner;
use flow_core::runner::{Options, Process, RunnerError, Spawned, Start};
use flow_core::workflow::{Agent, Cli, Effort};
use serde_json::Value;
use tempfile::TempDir;
use tokio::process::Command;
use uuid::Uuid;

/// The folders of a test: the one of the runner, a worktree, and the prompts.
struct Place(TempDir);

impl Place {
    fn new() -> Self {
        let place = Self(tempfile::tempdir().expect("a folder"));

        fs::create_dir(place.path("worktree")).expect("a folder");
        place
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    async fn process(&self) -> Process {
        self.process_with(BTreeMap::new()).await
    }

    async fn process_with(&self, repos: BTreeMap<String, PathBuf>) -> Process {
        let options = Options {
            program: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/claude.sh")),
            write: Duration::from_secs(1),
            start: Duration::from_secs(30),
            grace: Duration::from_secs(2),
        };
        let urls = (
            "http://127.0.0.1:9/mcp".to_owned(),
            "http://127.0.0.1:9/turns".to_owned(),
        );
        let process = Process::with(
            self.path("process"),
            urls,
            Some(self.path("worktrees")),
            repos,
            options,
        );

        process.await.unwrap_or_else(|error| panic!("{error}"))
    }

    /// Starts the agent of `conversation`, whose made-up Claude has `modes`, with `prompt`.
    async fn start(
        &self,
        process: &Process,
        conversation: &str,
        modes: &str,
        prompt: &str,
    ) -> Result<Spawned, RunnerError> {
        self.start_again(process, conversation, modes, prompt, false)
            .await
    }

    async fn start_again(
        &self,
        process: &Process,
        conversation: &str,
        modes: &str,
        prompt: &str,
        resume: bool,
    ) -> Result<Spawned, RunnerError> {
        let id = Uuid::new_v4();

        self.start_as(process, (conversation, id), modes, prompt, resume)
            .await
    }

    /// As [`Place::start_again`], for the conversation `id`.
    async fn start_as(
        &self,
        process: &Process,
        (conversation, id): (&str, Uuid),
        modes: &str,
        prompt: &str,
        resume: bool,
    ) -> Result<Spawned, RunnerError> {
        let file = self.path(&format!("{conversation}.md"));
        let agent = Agent {
            cli: Cli::Claude,
            model: modes.to_owned(),
            effort: Effort::Low,
            stateless: false,
            system: Vec::new(),
        };

        fs::write(&file, prompt).expect("it writes");
        process
            .start(Start {
                run: "flow-12",
                title: "4thlabs/flow #12 write",
                worktree: &self.path("worktree"),
                conversation,
                id,
                resume,
                agent: &agent,
                system: None,
                prompt: &file,
            })
            .await
    }

    /// The text of each message that the made-up Claude read, in order.
    fn received(&self) -> Vec<String> {
        let received = fs::read_to_string(self.path("worktree/received")).expect("it read some");

        received
            .lines()
            .map(|line| {
                let message: Value = serde_json::from_str(line).expect("JSON");

                message["message"]["content"][0]["text"]
                    .as_str()
                    .expect("a text")
                    .to_owned()
            })
            .collect()
    }

    fn file_of(&self, spawned: &Spawned) -> PathBuf {
        self.path("process").join(format!("{}.json", spawned.id))
    }
}

/// When the process `pid` started, as the runner reads it.
fn start_time(pid: u32) -> String {
    let output = StdCommand::new("ps")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .env("LC_ALL", "C")
        .output()
        .expect("ps runs");

    String::from_utf8(output.stdout)
        .expect("UTF-8")
        .trim()
        .to_owned()
}

/// Whether the process `pid` is there, and not a zombie that waits to be reaped.
fn is_alive(pid: u32) -> bool {
    let output = StdCommand::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps runs");
    let stat = String::from_utf8(output.stdout).expect("UTF-8");

    !stat.trim().is_empty() && !stat.trim().starts_with('Z')
}

#[tokio::test]
async fn an_agent_starts_and_reads_its_messages() {
    let place = Place::new();
    let process = place.process().await;
    let spawned = place
        .start(&process, "1-write", "last", "Write.")
        .await
        .expect("it starts");

    assert!(process.is_running(&spawned).await.expect("it says"));
    assert!(place.file_of(&spawned).exists());
    // It answered its first prompt.
    assert!(process.is_at_rest(&spawned).await.expect("it says"));
    assert_eq!(
        process.find(&place.path("worktree"), "1-write").await,
        Ok(Some(spawned.clone()))
    );

    // Never answered: it is at work until the next one.
    process
        .send(&spawned, "Go on, hush.")
        .await
        .expect("it is sent");
    assert!(!process.is_at_rest(&spawned).await.expect("it says"));

    // It ends once it has read it.
    process
        .send(&spawned, "The last one.")
        .await
        .expect("it is sent");
    process.ended(&spawned).await.expect("it has ended");
    assert_eq!(
        place.received(),
        ["Write.", "Go on, hush.", "The last one."]
    );
    process.stop(&spawned).await.expect("it is stopped already");
    assert!(!process.is_running(&spawned).await.expect("it says"));
    assert!(!place.file_of(&spawned).exists());
    assert_eq!(
        process.find(&place.path("worktree"), "1-write").await,
        Ok(None)
    );
    process.send(&spawned, "x").await.expect_err("it has ended");
}

#[tokio::test]
async fn a_long_first_prompt_reaches_the_agent_whole() {
    let place = Place::new();
    let process = place.process().await;
    let prompt = format!("{}\n\"quoted\" \\ end", "Écris ça. ".repeat(15_000));

    assert!(prompt.chars().count() > 130_000);

    let spawned = place
        .start(&process, "1-write", "", &prompt)
        .await
        .expect("it starts");

    assert_eq!(place.received(), [prompt]);
    process.stop(&spawned).await.expect("it stops");
}

#[tokio::test]
async fn an_agent_that_writes_much_is_not_stopped() {
    let place = Place::new();
    let process = place.process().await;
    let spawned = place
        .start(&process, "1-write", "loud,last", "Write.")
        .await
        .expect("it starts");

    process
        .send(&spawned, "The last one.")
        .await
        .expect("it is sent");
    process.ended(&spawned).await.expect("it has ended");
    assert_eq!(place.received(), ["Write.", "The last one."]);
}

#[tokio::test]
async fn an_agent_that_does_not_read_is_stopped() {
    let place = Place::new();
    let process = place.process().await;
    let spawned = place
        .start(&process, "1-write", "deaf", "Write.")
        .await
        .expect("it starts");

    // More than its pipe holds.
    let error = process
        .send(&spawned, &"x".repeat(1024 * 1024))
        .await
        .expect_err("it does not read");

    assert!(
        matches!(&error, RunnerError::NoAnswer(why) if why.contains("was stopped")),
        "{error}"
    );
    assert!(!process.is_running(&spawned).await.expect("it says"));
}

#[tokio::test]
async fn a_stop_ends_what_the_agent_started() {
    let place = Place::new();
    let process = place.process().await;
    let spawned = place
        .start(&process, "1-write", "child", "Write.")
        .await
        .expect("it starts");
    let child = fs::read_to_string(place.path("worktree/child.pid")).expect("a child");
    let child: u32 = child.trim().parse().expect("a pid");

    assert!(is_alive(child));
    process.stop(&spawned).await.expect("it stops");
    assert!(!is_alive(child));
}

#[tokio::test]
async fn why_an_agent_ended_holds_no_secret() {
    let place = Place::new();
    let process = place.process().await;
    let spawned = place
        .start(&process, "1-write", "failing,secret", "Write.")
        .await
        .expect("it starts");

    assert_eq!(process.why_ended(&spawned).await, None);
    process.send(&spawned, "Go on.").await.expect("it is sent");
    process.ended(&spawned).await.expect("it has ended");

    let why = process.why_ended(&spawned).await.expect("it knows");

    assert_eq!(
        why,
        "it exited with 3: Limit reached; it wrote: the API said: Bearer REDACTED token=REDACTED"
    );
    // Once read, nothing of it is kept.
    assert_eq!(process.why_ended(&spawned).await, None);
    assert!(!process.is_running(&spawned).await.expect("it says"));
    process.ended(&spawned).await.expect("it has ended");
}

#[tokio::test]
async fn a_start_whose_file_cannot_be_written_did_not_start() {
    let place = Place::new();
    let process = place.process().await;
    let id = Uuid::new_v4();

    // Where the file of the agent would be written first.
    fs::create_dir_all(place.path("process").join(format!("{id}.json.new"))).expect("a folder");

    let error = place
        .start_as(&process, ("1-write", id), "", "Write.", false)
        .await
        .expect_err("it has no file");

    assert!(matches!(&error, RunnerError::Start(_)), "{error}");
}

#[tokio::test]
async fn a_stop_ends_what_left_the_group_and_waits_no_longer_for_it() {
    let place = Place::new();
    let process = place.process().await;
    let spawned = place
        .start(&process, "1-write", "escape", "Write.")
        .await
        .expect("it starts");
    let escaped = fs::read_to_string(place.path("worktree/escaped.pid")).expect("a pid");
    let began = std::time::Instant::now();
    let stopped = process.stop(&spawned).await;
    let took = began.elapsed();

    stopped.expect("it stops");
    // It is in a session of its own, as a command of Claude is, and it has the mark of the agent.
    assert!(!is_alive(escaped.trim().parse().expect("a pid")));
    // It held the output: the last lines get one grace, of 2 s, and not one for each pipe.
    assert!(took < Duration::from_secs(3), "{took:?}");
}

#[tokio::test]
async fn a_start_that_fails_says_why() {
    let place = Place::new();
    let process = place.process().await;

    // As Claude, for a conversation that it does not have.
    let error = place
        .start_again(&process, "1-write", "gone", "Write.", true)
        .await
        .expect_err("it has no such conversation");

    assert!(
        matches!(&error, RunnerError::Start(why) if why.contains("it exited with 1; it wrote: No conversation found")),
        "{error}"
    );

    // Said on its errors alone: the end of the agent takes them for why it ended, and the sign stays.
    let error = place
        .start_again(&process, "4-write", "lost", "Write.", true)
        .await
        .expect_err("it has no such conversation");

    assert!(
        matches!(&error, RunnerError::Start(why) if why.contains("it exited with 1; it wrote: No conversation found")),
        "{error}"
    );

    let error = place
        .start(&process, "2-write", "mcp", "Write.")
        .await
        .expect_err("it has no tools");

    assert!(
        matches!(&error, RunnerError::Start(why) if why.contains("its MCP server of flow did not start: failed")),
        "{error}"
    );

    let error = place
        .start(&process, "3-write", "", " \n")
        .await
        .expect_err("it has no prompt");

    assert!(
        matches!(&error, RunnerError::Start(why) if why.contains("no text")),
        "{error}"
    );

    // None is left.
    let left = fs::read_dir(place.path("process")).expect("the folder");
    let left: Vec<_> = left
        .map(|entry| entry.expect("an entry").file_name())
        .filter(|name| name != "lock")
        .collect();

    assert!(left.is_empty(), "{left:?}");
}

#[tokio::test]
async fn a_resume_that_fails_otherwise_keeps_its_conversation() {
    let place = Place::new();
    let process = place.process().await;

    for (conversation, modes, why) in [
        (
            "1-write",
            "broken",
            "it wrote: Error: the configuration cannot be read",
        ),
        (
            "2-write",
            "mcp",
            "its MCP server of flow did not start: failed",
        ),
    ] {
        let error = place
            .start_again(&process, conversation, modes, "Write.", true)
            .await
            .expect_err("it does not go on");

        // The run waits for a restart, which goes on with the same conversation.
        assert!(
            matches!(&error, RunnerError::NoAnswer(said) if said.contains("did not go on with its conversation") && said.contains(why)),
            "{error}"
        );
    }

    // None is left.
    let left = fs::read_dir(place.path("process")).expect("the folder");
    let left: Vec<_> = left
        .map(|entry| entry.expect("an entry").file_name())
        .filter(|name| name != "lock")
        .collect();

    assert!(left.is_empty(), "{left:?}");
}

#[tokio::test]
async fn a_close_stops_every_agent() {
    let place = Place::new();
    let process = place.process().await;
    let first = place
        .start(&process, "1-write", "", "Write.")
        .await
        .expect("it starts");
    let second = place
        .start(&process, "2-read", "child", "Read.")
        .await
        .expect("it starts");
    let child = fs::read_to_string(place.path("worktree/child.pid")).expect("a child");

    process.close().await;

    for spawned in [&first, &second] {
        assert!(!process.is_running(spawned).await.expect("it says"));
        assert!(!place.file_of(spawned).exists());
    }

    assert!(!is_alive(child.trim().parse().expect("a pid")));

    // It starts no other agent, and the next flow has its folder.
    let error = place
        .start(&process, "3-write", "", "Write.")
        .await
        .expect_err("it is closed");

    assert!(matches!(&error, RunnerError::Start(_)), "{error}");

    let next = place.process().await;

    drop((process, next));
}

#[tokio::test]
async fn the_agents_that_an_earlier_flow_left_are_stopped() {
    let place = Place::new();
    let folder = place.path("process");
    let spawn = || {
        Command::new("sleep")
            .arg("1000")
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .expect("it starts")
    };
    let (left, mut other) = (spawn(), spawn());
    let write = |child: &tokio::process::Child, started: String| {
        let pid = child.id().expect("it runs");
        let spawned = Spawned {
            id: Uuid::new_v4(),
            pid,
            started,
            conversation: "1-write".to_owned(),
            worktree: place.path("worktree"),
        };
        let file = folder.join(format!("{}.json", spawned.id));

        fs::write(&file, serde_json::to_vec(&spawned).expect("JSON")).expect("it writes");
        file
    };

    fs::create_dir(&folder).expect("a folder");

    let left_file = write(&left, start_time(left.id().expect("it runs")));
    // Its pid now runs another process.
    let other_file = write(&other, "Thu Jan  1 00:00:00 1970".to_owned());

    // Awaited meanwhile, as its parent would: a zombie is still in its group.
    let mut left = left;
    let stopped = tokio::spawn(async move { left.wait().await });
    // Its leader has ended, as Claude does when its input closes with flow, and what it started still runs: one in its
    // group, and one in a session of its own, as Claude runs a command, with the mark of the agent.
    let id = Uuid::new_v4();
    let mut orphan = Command::new("sh")
        .args([
            "-c",
            "sleep 1000 & echo $! > orphan.pid; setsid sleep 1000 & echo $! > escaped.pid",
        ])
        .env("FLOW_AGENT", id.to_string())
        .current_dir(place.path("worktree"))
        .process_group(0)
        .spawn()
        .expect("it starts");
    let leader = orphan.id().expect("it runs");

    orphan.wait().await.expect("it ends");

    let child = fs::read_to_string(place.path("worktree/orphan.pid")).expect("a pid");
    let child: u32 = child.trim().parse().expect("a pid");
    let escaped = fs::read_to_string(place.path("worktree/escaped.pid")).expect("a pid");
    let escaped: u32 = escaped.trim().parse().expect("a pid");
    let orphan = Spawned {
        id,
        pid: leader,
        started: "Thu Jan  1 00:00:00 1970".to_owned(),
        conversation: "2-read".to_owned(),
        worktree: place.path("worktree"),
    };
    let orphan_file = folder.join(format!("{}.json", orphan.id));

    fs::write(&orphan_file, serde_json::to_vec(&orphan).expect("JSON")).expect("it writes");
    assert!(is_alive(child) && is_alive(escaped));

    let process = place.process().await;

    stopped
        .await
        .expect("it is awaited")
        .expect("it was stopped");
    assert!(!is_alive(child));
    assert!(!is_alive(escaped));
    assert!(!orphan_file.exists());
    assert_eq!(other.try_wait().expect("it says"), None);
    assert!(!left_file.exists());
    assert!(!other_file.exists());
    drop(process);
    other.kill().await.expect("it ends");
}

#[tokio::test]
async fn two_flows_never_share_the_folder() {
    let place = Place::new();
    let process = place.process().await;
    let urls = (String::new(), String::new());
    let again = Process::with(
        place.path("process"),
        urls,
        Some(place.path("worktrees")),
        BTreeMap::new(),
        Options::default(),
    );
    let error = again.await.expect_err("it is taken");

    assert!(
        matches!(&error, RunnerError::Refused { code, .. } if code == "folder_taken"),
        "{error}"
    );
    drop(process);
}

#[tokio::test]
async fn the_worktrees_are_made_by_git() {
    let place = Place::new();
    let git = |folder: &Path, args: &[&str]| {
        let output = StdCommand::new("git")
            .arg("-C")
            .arg(folder)
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .expect("git runs");

        assert!(output.status.success(), "{args:?}: {output:?}");
    };
    let origin = place.path("origin");

    fs::create_dir(&origin).expect("a folder");
    git(&origin, &["init", "--quiet", "--initial-branch=main"]);
    git(
        &origin,
        &[
            "-c",
            "user.name=x",
            "-c",
            "user.email=x@example.com",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "x",
        ],
    );
    git(place.0.path(), &["clone", "--quiet", "origin", "repo"]);

    let repos = BTreeMap::from([("4thlabs/flow".to_owned(), place.path("repo"))]);
    let process = place.process_with(repos).await;
    let error = process
        .make_worktree("4thlabs/other", "flow-12")
        .await
        .expect_err("it knows no such repository");

    assert!(
        matches!(&error, RunnerError::Refused { code, .. } if code == "no_worktree"),
        "{error}"
    );

    let worktree = process
        .make_worktree("4thlabs/flow", "flow-12")
        .await
        .expect("it is made");

    assert_eq!(worktree, place.path("worktrees/flow-12"));
    fs::write(worktree.join("new.txt"), "work").expect("it writes");

    let error = process
        .remove_worktree(&worktree)
        .await
        .expect_err("it has changes");

    assert!(
        matches!(&error, RunnerError::Refused { code, .. } if code == "worktree_stays"),
        "{error}"
    );
    fs::remove_file(worktree.join("new.txt")).expect("it is removed");
    process
        .remove_worktree(&worktree)
        .await
        .expect("it is removed");
    assert!(!worktree.exists());
}
