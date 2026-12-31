//! Starts agents in an `orca` made for the tests, and in the real one when asked:
//!
//! ```bash
//! cargo test -p flow-core --test orca -- --ignored
//! ```

use std::fs;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::process::Command;
use std::time::Duration;

use flow_core::Runner;
use flow_core::runner::{Orca, RunnerError, Start, Terminal};
use flow_core::workflow::{Agent, Cli, Effort};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use uuid::Uuid;

const GONE: &str = r#"{"ok": false, "error": {"code": "terminal_handle_stale", "message": "terminal_handle_stale"}}"#;

/// Where its program would tell the end of its turns.
const TURNS: &str = "http://127.0.0.1:9/turns";

/// Where an agent would find the tools of flow.
const TOOLS: &str = "http://127.0.0.1:9/mcp";

/// The id of the conversation of the agent.
const ID: Uuid = Uuid::from_u128(0x67e5_5044_10b1_426f_9247_bb68_0e5f_e0c8);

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
            stateless: true,
            system: Vec::new(),
        };

        fs::write(folder.path().join("system.md"), "Be brief.").expect("it writes");
        fs::write(folder.path().join("it's.md"), PROMPT).expect("it writes");

        Self { folder, agent }
    }

    fn path(&self, file: &str) -> PathBuf {
        self.folder.path().join(file)
    }

    /// Makes `orca` answer `answer` to `command`, such as `terminal-show`. At once: an `orca` that runs then reads the
    /// old answer or the new one, never a part of it.
    fn answers(&self, command: &str, answer: &str) {
        let written = self.path(&format!("{command}.json.new"));

        fs::write(&written, answer).expect("it writes");
        fs::rename(written, self.path(&format!("{command}.json"))).expect("it renames");
    }

    /// Starts the agent in a new conversation, with its prompt in `prompt`.
    async fn start(&self, prompt: &str) -> Result<Terminal, RunnerError> {
        self.start_again(prompt, false).await
    }

    /// Starts the agent, with its prompt in `prompt`, in the conversation [`ID`] when `resume`, else in a new one.
    async fn start_again(&self, prompt: &str, resume: bool) -> Result<Terminal, RunnerError> {
        let start = Start {
            run: "flow-12",
            title: "-flow 12",
            conversation: "1-the dev",
            id: ID,
            resume,
            worktree: self.folder.path(),
            agent: &self.agent,
            system: Some(&self.path("system.md")),
            prompt: &self.path(prompt),
        };

        orca().start(start).await
    }

    /// How many times `orca agent list` was called since the last [`Desk::calls`].
    fn looks(&self) -> usize {
        let calls = fs::read_to_string(self.path("calls")).unwrap_or_default();
        let calls: Vec<&str> = calls.lines().collect();

        calls
            .windows(2)
            .filter(|call| call == &["agent", "list"])
            .count()
    }

    /// The arguments of each call since the last time.
    fn calls(&self) -> Vec<String> {
        let calls = fs::read_to_string(self.path("calls")).expect("a call");

        fs::remove_file(self.path("calls")).expect("it is there");
        calls.lines().map(str::to_owned).collect()
    }
}

fn orca() -> Orca {
    Orca::new(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orca.sh"),
        TOOLS,
        TURNS,
    )
}

/// The words of the command that the agent of `desk` was started with, each on its line.
fn words(desk: &Desk) -> String {
    let folder = desk.folder.path().display();
    let calls = desk.calls();
    let command = calls[4].strip_prefix("--command=").expect("a command");

    assert_eq!(calls[..2], ["terminal", "create"]);
    assert_eq!(calls[2], format!("--worktree=path:{folder}"));
    assert_eq!(calls[3], "--title=-flow 12 (1-the dev)");

    // The shell prints the words of the command, each on its line, in place of running it.
    let words = command.replacen("exec claude", "printf '%s\\n' claude", 1);
    let printed = Command::new("sh").args(["-c", &words]).output();

    String::from_utf8(printed.expect("sh runs").stdout).expect("UTF-8")
}

/// The words that an agent of [`Desk`] is started with, where `id` is the option that names its conversation.
fn expected(desk: &Desk, id: &str) -> String {
    let folder = desk.folder.path().display();
    let tools = r#"{"mcpServers":{"flow":{"headers":{"X-Flow-Conversation":"1-the%20dev","X-Flow-Run":"flow-12"},"type":"http","url":"http://127.0.0.1:9/mcp"}}}"#;
    let hook = r#"[{"hooks":[{"headers":{"X-Flow-Run":"flow-12"},"timeout":600,"type":"http","url":"http://127.0.0.1:9/turns/1-the%20dev"}]}]"#;
    let settings = format!(r#"{{"hooks":{{"Stop":{hook},"StopFailure":{hook}}}}}"#);

    format!(
        "claude\n--permission-mode\nbypassPermissions\n--disallowedTools=AskUserQuestion,EnterPlanMode\n--model\nclaude-haiku-5-5\n--effort\nlow\n--append-system-prompt-file\n{folder}/system.md\n--settings\n{settings}\n--strict-mcp-config\n--mcp-config\n{tools}\n{id}\n{ID}\n--\n\
         {PROMPT}\n"
    )
}

#[tokio::test]
async fn an_agent_starts_with_its_prompt_as_it_is() {
    let desk = Desk::new();

    desk.start("it's.md").await.expect("it starts");

    assert_eq!(words(&desk), expected(&desk, "--session-id"));
}

#[tokio::test]
async fn an_agent_goes_on_with_its_conversation() {
    let desk = Desk::new();

    desk.start_again("it's.md", true).await.expect("it starts");

    assert_eq!(words(&desk), expected(&desk, "--resume"));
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

    let start = Start {
        run: "flow-12",
        title: "flow",
        conversation: "1-code",
        id: ID,
        resume: false,
        worktree: desk.folder.path(),
        agent: &desk.agent,
        system: None,
        prompt: Path::new("Cargo.toml"),
    };
    let error = orca().start(start).await.expect_err("a relative path");

    assert!(error.to_string().contains("not absolute"), "{error}");

    desk.agent.model = "a\nb".to_owned();

    let error = desk.start("it's.md").await.expect_err("a line break");

    assert_eq!(
        error.to_string(),
        "the agent did not start: \"a\\nb\" cannot be typed in a shell"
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

    for (answer, expected) in [
        (GONE, "the runner refused: terminal_handle_stale"),
        (
            r#"{"result": {"send": {"accepted": false}}}"#,
            "orca did not take the text: {\"send\":{\"accepted\":false}}",
        ),
    ] {
        desk.answers("terminal-send", answer);

        let error = orca().send(&terminal, "x").await.expect_err(answer);

        assert_eq!(error.to_string(), expected);
    }
}

#[tokio::test]
async fn an_agent_is_found_again_by_its_process() {
    let (desk, moved) = (Desk::new(), Desk::new());
    let terminal = desk.start("it's.md").await.expect("it starts");
    let handle = moved.folder.path().display();
    let listed = format!(
        r#"{{"result": {{"terminals": [{{"handle": "{handle}", "incarnationId": "agent"}}]}}}}"#
    );

    for command in ["terminal-show", "terminal-send", "terminal-close"] {
        desk.answers(command, GONE);
    }

    desk.answers("terminal-list", &listed);

    assert_eq!(orca().is_running(&terminal).await, Ok(true));
    orca().send(&terminal, "go on").await.expect("it is sent");
    orca().stop(&terminal).await.expect("it stops");

    let calls = moved.calls();

    for command in ["show", "send", "close"] {
        assert!(calls.contains(&command.to_owned()), "{calls:?}");
    }
}

#[tokio::test]
async fn an_agent_that_does_not_begin_is_stopped() {
    for (agents, show, expected) in [
        (
            r#"{"result": {"agents": [{"paneKey": "pane", "state": "waiting"}]}}"#,
            r#"{"result": {"terminal": {"connected": true, "preview": "Do you trust?"}}}"#,
            "the agent did not start: it asks something in its terminal: Do you trust?",
        ),
        (
            r#"{"result": {"agents": [{"paneKey": "other", "state": "working"}]}}"#,
            GONE,
            "the agent did not start: it ended at once",
        ),
        // It ended after its SessionStart, and Orca keeps its row.
        (
            r#"{"result": {"agents": [{"paneKey": "pane", "state": "done", "lastAssistantMessage": null}]}}"#,
            r#"{"result": {"terminal": {"connected": false}}}"#,
            "the agent did not start: it ended at once",
        ),
    ] {
        let desk = Desk::new();

        desk.answers("agent-list", agents);
        desk.answers("terminal-show", show);

        let error = desk.start("it's.md").await.expect_err(expected);

        assert_eq!(error.to_string(), expected);
        assert!(desk.calls().contains(&"close".to_owned()));
    }
}

/// Orca lists a Claude as done from its SessionStart, before it has taken its prompt: a message then would be lost.
#[tokio::test]
async fn an_agent_begins_once_it_has_taken_its_prompt() {
    for begun in [
        r#""state": "working", "lastAssistantMessage": null"#,
        r#""state": "done", "lastAssistantMessage": "ok""#,
    ] {
        let desk = Desk::new();

        desk.answers(
            "agent-list",
            r#"{"result": {"agents": [{"paneKey": "pane", "state": "done", "lastAssistantMessage": null}]}}"#,
        );

        let mut start = pin!(desk.start("it's.md"));
        let looked_twice = async {
            while desk.looks() < 2 {
                tokio::task::yield_now().await;
            }
        };

        tokio::select! {
            biased;
            started = &mut start => panic!("it began at its SessionStart: {started:?}"),
            () = looked_twice => {}
        }

        // As Orca, which may give no last message at all.
        desk.answers(
            "agent-list",
            r#"{"result": {"agents": [{"paneKey": "pane", "state": "done"}]}}"#,
        );

        let looks = desk.looks();
        let looked_again = async {
            while desk.looks() < looks + 2 {
                tokio::task::yield_now().await;
            }
        };

        tokio::select! {
            biased;
            started = &mut start => panic!("it began with no last message: {started:?}"),
            () = looked_again => {}
        }

        let agents = format!(r#"{{"result": {{"agents": [{{"paneKey": "pane", {begun}}}]}}}}"#);

        desk.answers("agent-list", &agents);
        start.await.expect(begun);
    }
}

/// It may have started all the same: a start error would say that it does not run.
#[tokio::test]
async fn an_agent_that_does_not_begin_nor_stop_may_be_there() {
    let desk = Desk::new();

    desk.answers(
        "agent-list",
        r#"{"result": {"agents": [{"paneKey": "pane", "state": "waiting"}]}}"#,
    );
    desk.answers(
        "terminal-wait",
        r#"{"result": {"wait": {"satisfied": false}}}"#,
    );

    let error = desk.start("it's.md").await.expect_err("it may be there");

    assert_eq!(
        error,
        RunnerError::NoAnswer(
            "the agent did not start: it asks something in its terminal: what it shows; and it may still be there: \
             the agent has not ended"
                .to_owned()
        )
    );
}

/// Only a terminal whose process runs, with the name of the conversation at the end of its title.
#[tokio::test]
async fn the_agent_that_a_start_left_is_found_by_its_conversation() {
    let desk = Desk::new();
    let folder = desk.folder.path();
    let terminal = |handle: &str, title: &str, incarnation: Option<&str>, connected: bool| {
        serde_json::json!({
            "handle": handle,
            "title": title,
            "incarnationId": incarnation,
            "connected": connected,
            "tabId": "tab",
            "leafId": format!("leaf-{handle}"),
        })
    };
    let listed = serde_json::json!({"result": {"terminals": [
        terminal("other", "-flow 12 (123-x)", Some("a"), true),
        terminal("ended", "-flow 12 (23-x)", None, false),
        terminal("shell", "-flow 12 (23-x)", Some("b"), false),
        terminal("agent", "-flow 12 (23-x)", Some("c"), true),
    ]}});

    desk.answers("terminal-list", &listed.to_string());

    let found = orca().find(folder, "23-x").await.expect("it tells");
    let found = found.expect("the agent");

    assert_eq!(
        desk.calls(),
        [
            "terminal".to_owned(),
            "list".to_owned(),
            format!("--worktree=path:{}", folder.display()),
            "--json".to_owned(),
        ]
    );

    // The same terminal as the one that the start gives.
    desk.answers(
        "terminal-create",
        r#"{"ok": true, "result": {"terminal": {"handle": "agent", "paneKey": "tab:leaf-agent", "incarnationId": "c"}}}"#,
    );
    desk.answers(
        "agent-list",
        r#"{"result": {"agents": [{"paneKey": "tab:leaf-agent", "state": "working"}]}}"#,
    );

    let started = desk.start("it's.md").await.expect("it starts");

    assert_eq!(found, started);
    assert_eq!(orca().find(folder, "3-x").await, Ok(None));
}

/// No agent runs in a worktree that is gone, which Orca no longer knows.
#[tokio::test]
async fn no_agent_is_found_in_a_worktree_that_is_gone() {
    let desk = Desk::new();
    let gone = desk.path("gone");

    assert_eq!(orca().find(&gone, "23-x").await, Ok(None));

    // Orca no longer knows it, and its folder is there.
    desk.answers(
        "terminal-list",
        r#"{"ok": false, "error": {"code": "selector_not_found", "message": "selector_not_found"}}"#,
    );
    orca()
        .find(desk.folder.path(), "23-x")
        .await
        .expect_err("it is there");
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
        (r#"{"error": {"code": "terminal_gone"}}"#, Ok(false)),
        (
            r#"{"error": {"code": "runtime_unavailable", "message": "busy"}}"#,
            Err("the runner refused: runtime_unavailable: busy"),
        ),
        (
            r#"{"result": {}}"#,
            Err("orca gave no /terminal/connected: {}"),
        ),
    ] {
        desk.answers("terminal-show", answer);

        let running = orca().is_running(&terminal).await;

        assert_eq!(
            running.map_err(|error| error.to_string()),
            expected.map_err(str::to_owned)
        );
    }
}

#[tokio::test]
async fn an_agent_at_rest_is_told_from_one_at_work() {
    let desk = Desk::new();
    let terminal = desk.start("it's.md").await.expect("it starts");

    for (state, expected) in [("working", false), ("waiting", false), ("done", true)] {
        let agents =
            format!(r#"{{"result": {{"agents": [{{"paneKey": "pane", "state": "{state}"}}]}}}}"#);

        desk.answers("agent-list", &agents);
        assert_eq!(orca().is_at_rest(&terminal).await, Ok(expected), "{state}");
    }

    for answer in [
        r#"{"error": {"code": "runtime_unavailable"}}"#,
        r#"{"result": {"agents": [{"paneKey": "other", "state": "done"}]}}"#,
    ] {
        desk.answers("agent-list", answer);
        orca().is_at_rest(&terminal).await.expect_err(answer);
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

    desk.answers("terminal-close", GONE);
    orca().stop(&terminal).await.expect("it had ended");

    desk.answers("terminal-close", r#"{"error": {"code": "no"}}"#);
    orca().stop(&terminal).await.expect_err("it is refused");

    desk.answers("terminal-close", r#"{"result": {}}"#);
    desk.answers(
        "terminal-wait",
        r#"{"result": {"wait": {"satisfied": false}}}"#,
    );
    orca().stop(&terminal).await.expect_err("it still runs");
}

#[tokio::test]
async fn an_orca_that_does_not_answer_is_told() {
    let desk = Desk::new();

    desk.answers("terminal-create", "no JSON");

    let error = desk.start("it's.md").await.expect_err("no JSON");

    assert!(matches!(error, RunnerError::NoAnswer(_)), "{error}");

    let terminal = Desk::new().start("it's.md").await.expect("it starts");
    let error = Orca::new("/nowhere/orca", TOOLS, TURNS)
        .is_running(&terminal)
        .await;

    assert!(matches!(error, Err(RunnerError::NoAnswer(_))), "{error:?}");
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
async fn the_end_of_an_agent_is_told() {
    let desk = Desk::new();
    let terminal = desk.start("it's.md").await.expect("it starts");

    desk.calls();
    assert_eq!(orca().ended(&terminal).await, Ok(()));
    assert_eq!(desk.calls()[..2], ["terminal", "wait"]);

    // It had ended before.
    desk.answers("terminal-wait", GONE);
    assert_eq!(orca().ended(&terminal).await, Ok(()));

    desk.answers(
        "terminal-wait",
        r#"{"error": {"code": "x", "message": "x"}}"#,
    );
    orca().ended(&terminal).await.expect_err("orca cannot tell");
}

#[tokio::test]
async fn a_worktree_is_made_from_the_last_main() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = |name: &str| folder.path().join(name);
    let git = |at: &str, args: &[&str]| {
        let author = ["-c", "user.name=x", "-c", "user.email=x@example.com"];
        let mut git = Command::new("git");

        // Set in a hook, they would send the commit of the test to its repository.
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            git.env_remove(name);
        }

        let output = git.arg("-C").arg(path(at)).args(author).args(args).output();
        let output = output.expect("git runs");

        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).expect("UTF-8")
    };
    let commit = || {
        git(
            "origin",
            &["commit", "--quiet", "--allow-empty", "--message=x"],
        )
    };

    fs::create_dir(path("origin")).expect("a folder");
    git("origin", &["init", "--quiet", "--initial-branch=main"]);
    commit();
    git(".", &["clone", "--quiet", "origin", "repo"]);
    commit();
    std::os::unix::fs::symlink(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orca.sh"),
        path("orca"),
    )
    .expect("a link");

    let setup = |project: &str, host: &str, at: &str| {
        format!(
            r#"{{"projectId": "github:{project}", "hostId": "{host}", "repoId": "{at}", "path": "{}"}}"#,
            path(at).display()
        )
    };
    let setups = [
        setup("4thlabs/other", "local", "other"),
        setup("4thlabs/flow", "ssh:x", "far"),
        setup("4thlabs/Flow", "local", "repo"),
        setup("x/not4thlabs/flow", "local", "other"),
        setup("4thlabs/twice", "local", "repo"),
        setup("4thlabs/twice", "local", "other"),
    ]
    .map(|setup| setup.replace("github:x", "git:forge.example.com"));

    for (file, answer) in [
        (
            "project-setups",
            format!(r#"{{"result": {{"setups": [{}]}}}}"#, setups.join(",")),
        ),
        (
            "worktree-create",
            r#"{"result": {"worktree": {"path": "/w/flow-12"}}}"#.to_owned(),
        ),
    ] {
        fs::write(path(&format!("{file}.json")), answer).expect("it writes");
    }

    let orca = Orca::new(path("orca"), TOOLS, TURNS);
    let made = orca.make_worktree("4thlabs/flow", "flow-12").await;

    assert_eq!(made, Ok("/w/flow-12".into()));
    assert_eq!(
        git("repo", &["rev-parse", "origin/main"]),
        git("origin", &["rev-parse", "main"])
    );

    let calls = fs::read_to_string(path("calls")).expect("the calls");

    assert!(
        calls.contains(
            "worktree\ncreate\n--repo=id:repo\n--name=flow-12\n--branch=flow-12\n--no-parent\n"
        ),
        "{calls}"
    );

    // On another forge than GitHub, the id has its host too.
    git(".", &["clone", "--quiet", "origin", "other"]);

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
}

#[tokio::test]
async fn a_worktree_with_changes_stays() {
    let desk = Desk::new();
    let removed = async || orca().remove_worktree(desk.folder.path()).await;

    desk.answers("worktree-rm", r#"{"result": {"removed": true}}"#);
    assert_eq!(removed().await, Ok(()));

    let calls = desk.calls();

    assert_eq!(calls[..2], ["worktree", "rm"]);
    assert!(!calls.iter().any(|arg| arg == "--force"), "{calls:?}");

    // Orca no longer knows it, and its folder is there.
    desk.answers(
        "worktree-rm",
        r#"{"error": {"code": "selector_not_found"}}"#,
    );
    removed().await.expect_err("it is there");
    desk.answers(
        "worktree-rm",
        r#"{"error": {"code": "runtime_error", "message": "?? x"}}"#,
    );
    removed().await.expect_err("it has a change");
}

#[tokio::test]
#[ignore = "it starts a Claude in the real Orca, from a worktree that Orca knows"]
async fn a_claude_in_orca_works_reads_a_message_and_stops() {
    let program = std::env::var("ORCA_CLI_COMMAND").unwrap_or_else(|_| "orca".to_owned());
    let orca = Orca::new(program, TOOLS, TURNS);
    let desk = Desk::new();
    let worktree = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = listener.local_addr().expect("its address");
    let prompt = format!("Run `curl -s http://{address}/first`.");

    fs::write(desk.path("prompt.md"), prompt).expect("it writes");

    let start = Start {
        run: "flow-12",
        title: "flow test",
        conversation: "1-works",
        id: Uuid::new_v4(),
        resume: false,
        worktree: worktree.expect("the worktree"),
        agent: &desk.agent,
        system: Some(&desk.path("system.md")),
        prompt: &desk.path("prompt.md"),
    };
    let terminal = orca.start(start).await.expect("it starts");
    let found = orca.find(start.worktree, start.conversation).await;
    let message = format!("Then run `curl -s http://{address}/second`, then stop.");
    // At once: an agent that has not begun would lose it. It reads the message with its prompt, before its first
    // command, so a prompt that said to stop after `/first` would tell it not to run `/second`.
    let sent = orca.send(&terminal, &message).await;
    // Its first command waits for the answer of `called`.
    let at_work = orca.is_at_rest(&terminal).await;
    let first = called(&listener).await;
    let second = called(&listener).await;
    let rests = async { while orca.is_at_rest(&terminal).await != Ok(true) {} };
    let rested = tokio::time::timeout(Duration::from_secs(90), rests).await;
    let running = orca.is_running(&terminal).await;

    // Before the checks, so that none of them leaves the agent there.
    let (stopped, ended) = tokio::join!(orca.stop(&terminal), orca.ended(&terminal));

    stopped.expect("it stops");
    ended.expect("it tells");

    assert_eq!((first.as_str(), second.as_str()), ("/first", "/second"));
    assert_eq!((sent, running), (Ok(()), Ok(true)));
    assert_eq!((at_work, rested), (Ok(false), Ok(())));
    assert_eq!(found, Ok(Some(terminal.clone())));
    assert_eq!(orca.is_running(&terminal).await, Ok(false));
    assert_eq!(
        orca.find(start.worktree, start.conversation).await,
        Ok(None)
    );
    orca.send(&terminal, "x").await.expect_err("it has ended");
    orca.stop(&terminal).await.expect("it is stopped already");
}

#[tokio::test]
#[ignore = "it starts a Claude in the real Orca, from a worktree that Orca knows"]
async fn a_claude_in_orca_goes_on_with_its_conversation() {
    let program = std::env::var("ORCA_CLI_COMMAND").unwrap_or_else(|_| "orca".to_owned());
    let orca = Orca::new(program, TOOLS, TURNS);
    let desk = Desk::new();
    let worktree = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = listener.local_addr().expect("its address");
    // Made at random, so that only the first conversation knows it.
    let word = format!("w{}", &Uuid::new_v4().simple().to_string()[..10]);
    let first = format!(
        "Remember the word `{word}`: you will need it later. Run `curl -s http://{address}/first`, then stop."
    );
    let again = format!(
        "Run `curl -s http://{address}/WORD`, where WORD is the word that you were asked to remember, then stop."
    );

    fs::write(desk.path("first.md"), first).expect("it writes");
    fs::write(desk.path("again.md"), again).expect("it writes");

    let id = Uuid::new_v4();
    let start = |prompt: &str, resume: bool| {
        let (system, prompt) = (desk.path("system.md"), desk.path(prompt));
        let worktree = worktree.expect("the worktree").to_owned();
        let (orca, agent) = (&orca, &desk.agent);

        async move {
            let start = Start {
                run: "flow-12",
                title: "flow test",
                conversation: "1-goes-on",
                id,
                resume,
                worktree: &worktree,
                agent,
                system: Some(&system),
                prompt: &prompt,
            };

            orca.start(start).await.expect("it starts")
        }
    };
    let rests = async |terminal: &Terminal| {
        let rests = async { while orca.is_at_rest(terminal).await != Ok(true) {} };

        tokio::time::timeout(Duration::from_secs(90), rests).await
    };

    let terminal = start("first.md", false).await;
    let first = called(&listener).await;
    let rested = rests(&terminal).await;
    // Ended before the next start, so that no two processes ever share the conversation.
    let (stopped, ended) = tokio::join!(orca.stop(&terminal), orca.ended(&terminal));

    stopped.expect("it stops");
    ended.expect("it tells");
    assert_eq!((first.as_str(), rested), ("/first", Ok(())));

    let terminal = start("again.md", true).await;
    let again = called(&listener).await;
    let (stopped, ended) = tokio::join!(orca.stop(&terminal), orca.ended(&terminal));

    stopped.expect("it stops");
    ended.expect("it tells");
    assert_eq!(again, format!("/{word}"));
}

#[tokio::test]
#[ignore = "it starts a Claude in the real Orca, from a worktree that Orca knows"]
async fn a_claude_in_orca_does_not_go_on_with_a_conversation_that_it_does_not_have() {
    let program = std::env::var("ORCA_CLI_COMMAND").unwrap_or_else(|_| "orca".to_owned());
    let orca = Orca::new(&program, TOOLS, TURNS);
    let desk = Desk::new();
    let worktree = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    let worktree = worktree.expect("the worktree");
    // Its own, as the other tests may start agents in the worktree at the same time, as its conversation is.
    let title = format!("flow test {}", Uuid::new_v4().simple());

    fs::write(desk.path("prompt.md"), "Stop.").expect("it writes");

    let start = Start {
        run: "flow-12",
        title: &title,
        conversation: "1-lost",
        id: Uuid::new_v4(),
        resume: true,
        worktree,
        agent: &desk.agent,
        system: Some(&desk.path("system.md")),
        prompt: &desk.path("prompt.md"),
    };
    let started = orca.start(start).await;

    // A terminal left by a start that went wrong is closed before the checks.
    if let Ok(terminal) = &started {
        orca.stop(terminal).await.expect("it stops");
    }

    let listed = Command::new(&program)
        .args(["terminal", "list", "--json"])
        .arg(format!("--worktree=path:{}", worktree.display()))
        .output()
        .expect("orca runs");
    let listed: serde_json::Value = serde_json::from_slice(&listed.stdout).expect("JSON");
    let terminals = listed["result"]["terminals"].as_array().cloned();
    let terminals = terminals.expect("the terminals");
    let left = terminals
        .iter()
        .filter(|terminal| terminal["title"] == format!("{title} (1-lost)").as_str());

    assert!(
        matches!(&started, Err(RunnerError::Start(_))),
        "{started:?}"
    );
    assert_eq!(left.count(), 0, "{terminals:?}");
}
