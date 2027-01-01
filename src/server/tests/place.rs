//! The place of a test of the program: its folders, its settings and a made-up `orca`, the program that it starts there,
//! and the calls of its tools, as an agent and as the user.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use flow_api::{Api, ApiClient, CONVERSATION, NewRun, RUN};
use quoll::client;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Child;

pub(crate) const WORKFLOW: &str = r#"
description = "Writes, then reads."
first = "Write"

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer" }
read  = { prompt = "read.md", agent = "writer" }

[state.Write]
do = "write"
next = [{ id = "W", to = "Read" }]

[state.Read]
do = "read"
next = [{ id = "R", to = "End" }]

[state.End]

[points.finding]
about = "Something to fix."
keys = { text = "text: What is wrong.", id = "id: Its name." }
"#;

/// Its paths start from its folder, not from the one of the tests.
pub(crate) const SETTINGS: &str = "
listen    = '127.0.0.1:0'
workflows = 'workflows'
runs      = 'runs'
parallel  = 1
language  = 'French'
orca      = './orca'
";

/// The folders of a test: the settings, a workflow and a worktree, and the token whose hash the settings hold.
pub(crate) struct Place {
    pub(crate) folder: TempDir,
    pub(crate) token: String,
}

/// Who calls flow.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Caller<'a> {
    /// The session of the user, which sends the token.
    Maintainer,
    /// A session at the tools of the user, which sends this `Authorization`, such as `Bearer <token>`, or none.
    Session(Option<&'a str>),
    /// An agent, which says its run and its conversation if they are given.
    Agent(Option<(&'a str, &'a str)>),
}

/// The program, which ends with the test.
pub(crate) struct Flow {
    pub(crate) program: Child,
    pub(crate) url: String,
    /// The second address, of the UI alone, when the settings ask for it.
    pub(crate) remote: Option<String>,
    pub(crate) token: String,
}

impl Place {
    pub(crate) fn new() -> Self {
        let (token, line) = made_token();
        let place = Self {
            folder: tempfile::tempdir().expect("a folder"),
            token,
        };
        let orca = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/orca.sh");
        fs::create_dir_all(place.path("workflows/small")).expect("a folder");
        fs::create_dir(place.path("worktree")).expect("a folder");
        std::os::unix::fs::symlink(orca, place.path("orca")).expect("a link");

        for (file, text) in [
            ("flow.toml", format!("{line}\n{SETTINGS}").as_str()),
            ("workflows/small/workflow.toml", WORKFLOW),
            (
                "workflows/small/write.md",
                "Write {{run.subject}} in {{run.language}}.",
            ),
            ("workflows/small/read.md", "Read."),
        ] {
            fs::write(place.path(file), text).expect("it writes");
        }

        place.repository("worktree");
        place
    }

    /// Makes the folder `worktree` of the place a repository, with one commit.
    pub(crate) fn repository(&self, worktree: &str) {
        self.git_in(worktree, &["init", "--quiet", "--initial-branch=issue-12"]);
        self.git_in(
            worktree,
            &[
                "-c",
                "user.name=x",
                "-c",
                "user.email=x@example.com",
                "commit",
                "--quiet",
                "--allow-empty",
                "--message=x",
            ],
        );
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Adds `text` at the end of the settings.
    pub(crate) fn add_settings(&self, text: &str) {
        let file = self.path("flow.toml");
        let settings = fs::read_to_string(&file).expect("the settings");

        fs::write(&file, format!("{settings}{text}")).expect("it writes");
    }

    /// Takes the hash of the token out of the settings: flow then has none.
    pub(crate) fn forget_token(&self) {
        let file = self.path("flow.toml");
        let settings = fs::read_to_string(&file).expect("the settings");
        let kept: Vec<&str> = settings
            .lines()
            .filter(|line| !line.starts_with("token_hash"))
            .collect();

        fs::write(&file, kept.join("\n")).expect("it writes");
    }

    /// Runs git in the folder `worktree` of the place.
    pub(crate) fn git_in(&self, worktree: &str, args: &[&str]) -> String {
        let mut git = Command::new("git");

        // Set in a hook, they would send the commit of the test to its repository.
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            git.env_remove(name);
        }

        let output = git.arg("-C").arg(self.path(worktree)).args(args).output();
        let output = output.expect("git runs");

        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout)
            .expect("UTF-8")
            .trim()
            .to_owned()
    }

    /// Starts the program, and waits until it listens.
    pub(crate) async fn serve(&self) -> Flow {
        self.serve_with(&[]).await
    }

    /// As [`Place::serve`], with these variables of the environment besides.
    pub(crate) async fn serve_with(&self, variables: &[(&str, std::ffi::OsString)]) -> Flow {
        let mut program = tokio::process::Command::new(env!("CARGO_BIN_EXE_flow"))
            .envs(variables.iter().map(|(name, value)| (name, value)))
            .arg("serve")
            .arg(self.path("flow.toml"))
            // Claude Code's files of the test, never the user's.
            .env("CLAUDE_CONFIG_DIR", self.path("claude"))
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("it starts");
        let mut log = BufReader::new(program.stderr.take().expect("its log")).lines();

        let mut remote = None;
        let url = loop {
            let line = log.next_line().await.expect("UTF-8").expect("it listens");

            if let Some((_, url)) = line.split_once("the UI of flow is also at ") {
                remote = Some(url.trim_end_matches("/api").to_owned());
            }

            if let Some((_, url)) = line.split_once("the tools of flow are at ") {
                break url.trim_end_matches("/mcp").to_owned();
            }
        };

        // The program goes on writing its log, to nobody.
        tokio::spawn(async move { while let Ok(Some(_)) = log.next_line().await {} });
        Flow {
            program,
            url,
            remote,
            token: self.token.clone(),
        }
    }

    /// The run `flow-<n>`, of the workflow of the place, in its worktree.
    pub(crate) fn new_run(&self, n: u32) -> NewRun {
        NewRun {
            workflow: "small".to_owned(),
            repo: "4thlabs/flow".to_owned(),
            subject: format!("#{n}"),
            title: None,
            brief: format!("#{n}"),
            worktree: Some(self.path("worktree").display().to_string()),
        }
    }

    pub(crate) fn report(&self, task: &str, outcome: &str, points: Value) -> Value {
        self.report_in("worktree", task, outcome, points)
    }

    /// A report of a run in the folder `worktree` of the place, whose `HEAD` it gives.
    pub(crate) fn report_in(
        &self,
        worktree: &str,
        task: &str,
        outcome: &str,
        points: Value,
    ) -> Value {
        let head = self.git_in(worktree, &["rev-parse", "HEAD"]);

        json!({"body": {
            "task": task, "outcome": outcome, "head": head, "summary": "It is so.", "points": points,
        }})
    }
}

impl Flow {
    /// How many sockets the program listens on: those of its descriptors that the kernel's tables of TCP say listen.
    pub(crate) fn listening(&self) -> usize {
        let pid = self.program.id().expect("it runs");
        let descriptors = fs::read_dir(format!("/proc/{pid}/fd")).expect("its descriptors");
        let sockets: BTreeSet<String> = descriptors
            .filter_map(|entry| fs::read_link(entry.ok()?.path()).ok())
            .filter_map(|link| {
                let inode = link.to_str()?.strip_prefix("socket:[")?.strip_suffix(']')?;

                Some(inode.to_owned())
            })
            .collect();
        let tables = ["tcp", "tcp6"].map(|table| {
            fs::read_to_string(format!("/proc/{pid}/net/{table}")).expect("the table")
        });

        tables
            .iter()
            .flat_map(|table| table.lines().skip(1))
            .map(|line| line.split_whitespace().collect::<Vec<_>>())
            // `0A` is the state of a socket that listens, and the tenth field its inode.
            .filter(|fields| fields.get(3) == Some(&"0A"))
            .filter(|fields| fields.get(9).is_some_and(|inode| sockets.contains(*inode)))
            .count()
    }

    /// The client of the api, as the UI calls it, with `token`.
    pub(crate) fn ui(&self, token: &str) -> ApiClient {
        let ui = client::builder().with(client::bearer(token));

        ui.build::<Api>(&*self.url).expect("a client")
    }

    /// The result of `method`, for `caller`.
    pub(crate) async fn ask(&self, caller: Caller<'_>, method: &str, params: Value) -> Value {
        let (path, token) = match caller {
            Caller::Agent(_) => ("/agent/mcp", None),
            Caller::Maintainer => ("/mcp", Some(format!("Bearer {}", self.token))),
            Caller::Session(authorization) => ("/mcp", authorization.map(str::to_owned)),
        };
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let mut request = reqwest::Client::new()
            .post(format!("{}{path}", self.url))
            .header("accept", "application/json, text/event-stream")
            .header("content-type", "application/json")
            .body(body.to_string());

        if let Caller::Agent(Some((run, conversation))) = caller {
            request = request.header(RUN, run).header(CONVERSATION, conversation);
        }

        if let Some(authorization) = token {
            request = request.header("authorization", authorization);
        }

        let answer = request.send().await.expect("it answers");
        let answer = answer.text().await.expect("it ends");
        let found = answer
            .lines()
            .map(|line| line.strip_prefix("data:").unwrap_or(line))
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|message| message["id"] == 1);

        found.unwrap_or_else(|| panic!("{method}: {answer}"))["result"].take()
    }

    /// What the program of the conversation `name` is told when it ends a turn, as the hook of Claude Code gives it.
    pub(crate) async fn turn(&self, run: &str, name: &str, turn: Value) -> (u16, Value) {
        let answer = reqwest::Client::new()
            .post(format!("{}/hooks/turns/{name}", self.url))
            .header("content-type", "application/json")
            .header(RUN, run)
            .body(turn.to_string())
            .send()
            .await
            .expect("it answers");
        let status = answer.status().as_u16();
        let text = answer.text().await.expect("it ends");

        (status, serde_json::from_str(&text).unwrap_or_default())
    }

    /// The names of the tools.
    pub(crate) async fn tools(&self, caller: Caller<'_>) -> Vec<String> {
        let list = self.ask(caller, "tools/list", json!({})).await;
        let tools = list["tools"].as_array().expect("tools").iter();

        tools
            .map(|tool| tool["name"].as_str().expect("a name").to_owned())
            .collect()
    }

    /// What the tool `name` answers, or its error.
    pub(crate) async fn call(
        &self,
        caller: Caller<'_>,
        name: &str,
        arguments: Value,
    ) -> Result<Value, String> {
        let params = json!({"name": name, "arguments": arguments});
        let result = self.ask(caller, "tools/call", params).await;
        let text = result["content"][0]["text"].as_str().unwrap_or_default();

        match result["isError"] == true {
            true => Err(text.to_owned()),
            false => Ok(serde_json::from_str(text).unwrap_or_else(|_| json!(text))),
        }
    }

    pub(crate) async fn show(&self) -> Value {
        let run = json!({"run": "flow-12"});

        self.call(Caller::Maintainer, "runs_show", run)
            .await
            .expect("the run")
    }
}

/// What `flow token` prints: the token, and the line of the settings.
pub(crate) fn made_token() -> (String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("token")
        .output();
    let output = output.expect("it runs");

    assert!(output.status.success(), "{output:?}");

    let printed = String::from_utf8(output.stdout).expect("UTF-8");
    let lines: Vec<&str> = printed.lines().collect();
    let [said, token, where_, line] = lines.as_slice() else {
        panic!("{printed}");
    };

    assert_eq!(
        *said,
        "The token, which flow keeps nowhere: give it to your session and to the UI."
    );
    assert_eq!(*where_, "The line of the settings, at their root:");
    (token.trim().to_owned(), line.trim().to_owned())
}
