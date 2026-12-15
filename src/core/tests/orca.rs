//! Starts agents in an `orca` made for the tests, and in the real one when asked:
//!
//! ```bash
//! cargo test -p flow-core --test orca -- --ignored
//! ```

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use flow_core::Orca;
use flow_core::orca::{OrcaError, Start, Terminal};
use flow_core::workflow::{Agent, Cli, Effort};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const GONE: &str = r#"{"ok": false, "error": {"code": "terminal_handle_stale", "message": "terminal_handle_stale"}}"#;

/// A prompt that a shell would change if it read it.
const PROMPT: &str = "- it's $HOME `id` \"{{x}}\" \\ é\n\n  the end";

/// A worktree with the files of an agent, and what `orca` answers there.
struct Desk {
    folder: TempDir,
    agent: Agent,
}

impl Desk {
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("a folder");
        let agent = Agent {
            cli: Cli::Claude,
            model: "claude-haiku-5-5".to_owned(),
            effort: Effort::Low,
            keep: false,
            system: Vec::new(),
        };

        fs::write(folder.path().join("system.md"), "Be brief.").expect("it writes");
        fs::write(folder.path().join("it's.md"), PROMPT).expect("it writes");

        Self { folder, agent }
    }

    fn path(&self, file: &str) -> PathBuf {
        self.folder.path().join(file)
    }

    /// Makes `orca terminal <command>` answer `answer`.
    fn answers(&self, command: &str, answer: &str) {
        fs::write(self.path(&format!("{command}.json")), answer).expect("it writes");
    }

    /// Starts the agent, whose prompt is in `prompt`.
    async fn start(&self, prompt: &str) -> Result<Terminal, OrcaError> {
        let start = Start {
            title: "-flow 12",
            worktree: self.folder.path(),
            agent: &self.agent,
            system: Some(&self.path("system.md")),
            prompt: &self.path(prompt),
        };

        orca().start(start).await
    }

    /// The arguments of each call since the last time.
    fn calls(&self) -> Vec<String> {
        let calls = fs::read_to_string(self.path("calls")).expect("a call");

        fs::remove_file(self.path("calls")).expect("it is there");
        calls.lines().map(str::to_owned).collect()
    }
}

fn orca() -> Orca {
    Orca::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orca.sh"))
}

#[tokio::test]
async fn an_agent_starts_with_its_prompt_as_it_is() {
    let desk = Desk::new();
    let folder = desk.folder.path().display();

    desk.start("it's.md").await.expect("it starts");

    let calls = desk.calls();
    let command = calls[4].strip_prefix("--command=").expect("a command");

    assert_eq!(calls[..2], ["terminal", "create"]);
    assert_eq!(calls[2], format!("--worktree=path:{folder}"));
    assert_eq!(calls[3], "--title=-flow 12");

    // The shell prints the words of the command, each on its line, in place of running it.
    let words = command.replacen("exec claude", "printf '%s\\n' claude", 1);
    let printed = Command::new("sh").args(["-c", &words]).output();
    let printed = String::from_utf8(printed.expect("sh runs").stdout).expect("UTF-8");

    assert_eq!(
        printed,
        format!(
            "claude\n--permission-mode\nbypassPermissions\n--model\nclaude-haiku-5-5\n--effort\nlow\n--append-system-prompt-file\n{folder}/system.md\n--\n\
             {PROMPT}\n"
        )
    );
}

#[tokio::test]
async fn an_agent_that_cannot_start_is_refused_before_orca() {
    let mut desk = Desk::new();

    fs::write(desk.path("empty.md"), "\n").expect("it writes");
    fs::create_dir(desk.path("folder.md")).expect("it is made");
    fs::write(desk.path("long.md"), "x".repeat(130 * 1024)).expect("it writes");

    for (prompt, expected) in [
        ("none.md", "No such file"),
        ("folder.md", "Is a directory"),
        ("empty.md", "the prompt has no text"),
        ("long.md", "has 133120 bytes"),
    ] {
        let error = desk.start(prompt).await.expect_err(prompt).to_string();

        assert!(error.contains(expected), "{error}");
    }

    desk.agent.model = "a\nb".to_owned();

    let error = desk.start("it's.md").await.expect_err("a line break");

    assert_eq!(
        error.to_string(),
        "the agent cannot start: \"a\\nb\" cannot be typed in a shell"
    );
    assert!(!desk.path("calls").exists());
}

#[tokio::test]
async fn a_message_goes_to_the_terminal() {
    let desk = Desk::new();
    let terminal = desk.start("it's.md").await.expect("it starts");

    desk.calls();
    orca().send(&terminal, "--go on").await.expect("it is sent");

    assert_eq!(desk.calls()[3..], ["--text=--go on", "--enter", "--json"]);

    desk.answers("send", GONE);

    let error = orca().send(&terminal, "x").await.expect_err("it has ended");

    assert_eq!(error.to_string(), "orca refused: terminal_handle_stale");
}

#[tokio::test]
async fn an_agent_that_ended_is_seen() {
    let desk = Desk::new();
    let terminal = desk.start("it's.md").await.expect("it starts");

    for (answer, expected) in [
        (r#"{"result": {"terminal": {"connected": true}}}"#, Ok(true)),
        (
            r#"{"result": {"terminal": {"connected": false}}}"#,
            Ok(false),
        ),
        (GONE, Ok(false)),
        (
            r#"{"error": {"code": "runtime_unavailable", "message": "busy"}}"#,
            Err("orca refused: runtime_unavailable: busy"),
        ),
        (
            r#"{"result": {}}"#,
            Err("orca terminal show does not say if it runs: {}"),
        ),
    ] {
        desk.answers("show", answer);

        let running = orca().is_running(&terminal).await;

        assert_eq!(
            running.map_err(|error| error.to_string()),
            expected.map_err(str::to_owned)
        );
    }
}

#[tokio::test]
async fn an_agent_stops() {
    let desk = Desk::new();
    let terminal = desk.start("it's.md").await.expect("it starts");

    desk.calls();
    orca().stop(&terminal).await.expect("it stops");

    let folder = desk.folder.path().display();
    let terminal_is = format!("--terminal={folder}");

    assert_eq!(
        desk.calls(),
        [
            ["terminal", "close", &terminal_is, "--tab", "--json"].as_slice(),
            &["terminal", "wait", &terminal_is, "--for=exit"],
            &["--timeout-ms=30000", "--json"],
        ]
        .concat()
    );

    desk.answers("close", GONE);
    orca().stop(&terminal).await.expect("it had ended");

    desk.answers("close", r#"{"error": {"code": "no"}}"#);
    orca().stop(&terminal).await.expect_err("it is refused");
}

#[tokio::test]
async fn an_orca_that_does_not_answer_is_told() {
    let desk = Desk::new();

    desk.answers("create", "no JSON");

    let error = desk.start("it's.md").await.expect_err("no JSON");

    assert!(matches!(error, OrcaError::NoAnswer(_)), "{error}");

    let terminal = Desk::new().start("it's.md").await.expect("it starts");
    let error = Orca::new("/nowhere/orca").is_running(&terminal).await;

    assert!(matches!(error, Err(OrcaError::NoAnswer(_))), "{error:?}");
}

/// Waits for the agent to call `listener`, and gives the path that it asks for.
async fn called(listener: &TcpListener) -> String {
    let call = async {
        let (mut stream, _) = listener.accept().await.expect("a call");
        let mut request = [0; 1024];
        let size = stream.read(&mut request).await.expect("a request");
        let answer = b"HTTP/1.1 204 No Content\r\n\r\n";

        stream.write_all(answer).await.expect("it answers");

        let request = String::from_utf8_lossy(&request[..size]);

        request.split(' ').nth(1).unwrap_or_default().to_owned()
    };

    let called = tokio::time::timeout(Duration::from_secs(90), call).await;

    called.unwrap_or_else(|_| "no call".to_owned())
}

#[tokio::test]
#[ignore = "it starts a Claude in the real Orca, from a worktree that Orca knows"]
async fn a_claude_in_orca_works_reads_a_message_and_stops() {
    let program = std::env::var("ORCA_CLI_COMMAND").unwrap_or_else(|_| "orca".to_owned());
    let orca = Orca::new(program);
    let desk = Desk::new();
    let worktree = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = listener.local_addr().expect("its address");
    let prompt = format!("Run `curl -s http://{address}/first`, then stop.");

    fs::write(desk.path("prompt.md"), prompt).expect("it writes");

    let start = Start {
        title: "flow test",
        worktree: worktree.expect("the worktree"),
        agent: &desk.agent,
        system: Some(&desk.path("system.md")),
        prompt: &desk.path("prompt.md"),
    };
    let terminal = orca.start(start).await.expect("it starts");
    let first = called(&listener).await;
    let message = format!("Now run `curl -s http://{address}/second`.");
    let sent = orca.send(&terminal, &message).await;
    let second = called(&listener).await;
    let running = orca.is_running(&terminal).await;

    // Before the checks, so that none of them leaves the agent there.
    orca.stop(&terminal).await.expect("it stops");

    assert_eq!((first.as_str(), second.as_str()), ("/first", "/second"));
    assert_eq!((sent, running), (Ok(()), Ok(true)));
    assert_eq!(orca.is_running(&terminal).await, Ok(false));
    orca.send(&terminal, "x").await.expect_err("it has ended");
    orca.stop(&terminal).await.expect("it is stopped already");
}
