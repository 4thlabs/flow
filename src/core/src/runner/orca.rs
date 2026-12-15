//! [`Orca`], the runner of the agents in Orca: each one runs in a terminal of its own, through the program `orca`.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::process::Command;
use tokio::time::timeout;

use super::{Runner, RunnerError, Start};
use crate::workflow::{Agent, Cli};

/// The longest that a call of `orca` runs.
const TIMEOUT: Duration = Duration::from_secs(60);

/// The time that one wait for the end of an agent lasts, before the next one.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The longest that an agent takes to begin its first prompt.
const START: Duration = Duration::from_secs(60);

/// The time between two looks at an agent that starts.
const LOOK: Duration = Duration::from_millis(250);

/// What ties `orca` to the terminal that it is called from.
const CALLER: [&str; 5] = [
    "ORCA_TERMINAL_HANDLE",
    "ORCA_PANE_KEY",
    "ORCA_TAB_ID",
    "ORCA_WORKTREE_ID",
    "ORCA_WORKSPACE_ID",
];

/// The longest prompt, in bytes. The agent gets it in one argument, and Linux takes none over 128 KiB.
const LONGEST_PROMPT: usize = 120 * 1024;

/// The runner that starts each agent in a terminal of Orca. Each worktree must be one that Orca knows.
#[derive(Debug, Clone)]
pub struct Orca {
    program: PathBuf,
    tools: String,
}

/// The terminal of an agent. It ends with the agent.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Terminal {
    /// Its name in Orca, which a restart of Orca changes.
    handle: String,
    /// Its place in Orca. A shell may take it after the agent.
    pane: String,
    /// The process that runs in it, the agent.
    incarnation: String,
    /// The worktree.
    worktree: PathBuf,
}

/// What `orca` prints.
#[derive(Debug, Deserialize)]
struct Answer {
    #[serde(default)]
    result: Value,
    error: Option<Refusal>,
}

#[derive(Debug, Deserialize)]
struct Refusal {
    code: String,
    #[serde(default)]
    message: String,
}

impl Orca {
    /// Calls `program`: `orca`, or its path. The agents get their tools of flow at the URL `tools`, by MCP.
    pub fn new(program: impl Into<PathBuf>, tools: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            tools: tools.into(),
        }
    }

    /// Waits until the agent of `terminal` has begun its first prompt: before, a message to it would be lost. Else says
    /// why, with what its terminal shows.
    async fn begun(&self, terminal: &Terminal) -> Result<(), String> {
        let begins = async {
            loop {
                match self.state(terminal).await?.as_deref() {
                    Some("working" | "done") => return Ok(None),
                    // Such as whether it can trust the folder, when Claude was never opened in the repository.
                    Some(_) => return Ok(Some("it asks something in its terminal")),
                    None if !self.is_running(terminal).await? => {
                        return Ok(Some("it ended at once"));
                    }
                    None => tokio::time::sleep(LOOK).await,
                }
            }
        };

        let why = match timeout(START, begins).await {
            Ok(Ok(None)) => return Ok(()),
            Ok(Ok(Some(why))) => why.to_owned(),
            Ok(Err(error)) => {
                let error: RunnerError = error;

                error.to_string()
            }
            Err(_) => format!("it did not begin in {START:?}"),
        };
        let shown = self.call_in(terminal, "show", &[]).await;
        let shown = shown.and_then(|result| text(&result, "/terminal/preview"));

        Err(shown.map_or(why.clone(), |shown| format!("{why}: {shown}")))
    }

    /// The state of the agent of `terminal`, or `None` before it has told Orca any.
    async fn state(&self, terminal: &Terminal) -> Result<Option<String>, RunnerError> {
        let worktree = [in_worktree(&terminal.worktree)];
        let result = self.call(["agent", "list"], &worktree).await?;
        let agent = find(&result, "/agents", "paneKey", &terminal.pane)?;

        agent.map(|agent| text(agent, "/state")).transpose()
    }

    /// The result of `orca terminal <command>` for `terminal`.
    async fn call_in(
        &self,
        terminal: &Terminal,
        command: &str,
        options: &[OsString],
    ) -> Result<Value, RunnerError> {
        self.call_in_for(TIMEOUT, terminal, command, options).await
    }

    /// As [`Self::call_in`], for a call that runs `limit` at most.
    async fn call_in_for(
        &self,
        limit: Duration,
        terminal: &Terminal,
        command: &str,
        options: &[OsString],
    ) -> Result<Value, RunnerError> {
        let call = async |handle: &str| {
            let mut args = vec![flag("--terminal=", handle)];

            args.extend_from_slice(options);
            self.call_for(limit, ["terminal", command], &args).await
        };
        let error = match call(&terminal.handle).await {
            Err(error) if is_gone(&error) => error,
            result => return result,
        };

        // The handle may be old, and the agent still there. Only its process tells: when it ends with an error, Orca may
        // open a shell at its place, which must never get a message.
        let worktree = [in_worktree(&terminal.worktree)];
        let listed = self.call(["terminal", "list"], &worktree).await?;
        let incarnation = &terminal.incarnation;

        match find(&listed, "/terminals", "incarnationId", incarnation)? {
            Some(found) => call(&text(found, "/handle")?).await,
            None => Err(error),
        }
    }

    /// The result of `orca <command> <args>`.
    async fn call(&self, command: [&str; 2], args: &[OsString]) -> Result<Value, RunnerError> {
        self.call_for(TIMEOUT, command, args).await
    }

    /// As [`Self::call`], for a call that runs `limit` at most.
    async fn call_for(
        &self,
        limit: Duration,
        command: [&str; 2],
        args: &[OsString],
    ) -> Result<Value, RunnerError> {
        let mut orca = Command::new(&self.program);

        orca.args(command)
            .args(args)
            .arg("--json")
            .stdin(Stdio::null())
            .kill_on_drop(true);

        for name in CALLER {
            orca.env_remove(name);
        }

        let no_answer =
            |why: String| RunnerError::NoAnswer(format!("orca {} {why}", command.join(" ")));
        let output = timeout(limit, orca.output())
            .await
            .map_err(|_| no_answer(format!("did not end in {limit:?}")))?
            .map_err(|error| no_answer(format!("did not run: {error}")))?;
        let answer: Answer = serde_json::from_slice(&output.stdout).map_err(|error| {
            let stderr = String::from_utf8_lossy(&output.stderr);

            no_answer(format!("{}, {error}: {}", output.status, stderr.trim()))
        })?;

        match answer.error {
            Some(Refusal { code, message }) => Err(RunnerError::Refused { code, message }),
            None => Ok(answer.result),
        }
    }
}

impl Runner for Orca {
    type Session = Terminal;

    async fn start(&self, start: Start<'_>) -> Result<Terminal, RunnerError> {
        check_files(start).await?;

        let args = [
            in_worktree(start.worktree),
            flag("--title=", start.title),
            flag("--command=", command(start, &self.tools)?),
        ];
        let result = self.call(["terminal", "create"], &args).await?;
        let read = |key: &str| text(&result, &format!("/terminal/{key}"));
        let terminal = Terminal {
            handle: read("handle")?,
            pane: read("paneKey")?,
            incarnation: read("incarnationId")?,
            worktree: start.worktree.to_owned(),
        };

        let Err(why) = self.begun(&terminal).await else {
            return Ok(terminal);
        };
        let stopped = match self.stop(&terminal).await {
            Ok(()) => String::new(),
            Err(error) => format!("; and it may still be there: {error}"),
        };

        Err(RunnerError::Start(format!("{why}{stopped}")))
    }

    async fn send(&self, terminal: &Terminal, text: &str) -> Result<(), RunnerError> {
        let options = [flag("--text=", text), "--enter".into()];
        let result = self.call_in(terminal, "send", &options).await?;

        yes(&result, "/send/accepted")?
            .then_some(())
            .ok_or_else(|| RunnerError::NoAnswer(format!("orca did not take the text: {result}")))
    }

    async fn is_running(&self, terminal: &Terminal) -> Result<bool, RunnerError> {
        match self.call_in(terminal, "show", &[]).await {
            Err(error) if is_gone(&error) => Ok(false),
            result => yes(&result?, "/terminal/connected"),
        }
    }

    async fn ended(&self, terminal: &Terminal) -> Result<(), RunnerError> {
        let exit = [
            "--for=exit".into(),
            flag("--timeout-ms=", DAY.as_millis().to_string()),
        ];

        loop {
            let waited = self
                .call_in_for(DAY + TIMEOUT, terminal, "wait", &exit)
                .await;

            let result = match waited {
                Err(error) if is_gone(&error) => return Ok(()),
                Err(RunnerError::Refused { code, .. }) if code == "timeout" => continue,
                result => result?,
            };

            if yes(&result, "/wait/satisfied")? {
                return Ok(());
            }
        }
    }

    async fn stop(&self, terminal: &Terminal) -> Result<(), RunnerError> {
        let exit = ["--for=exit".into(), "--timeout-ms=30000".into()];

        match self.call_in(terminal, "close", &["--tab".into()]).await {
            Err(error) if is_gone(&error) => return Ok(()),
            result => result?,
        };

        match self.call_in(terminal, "wait", &exit).await {
            Err(error) if is_gone(&error) => Ok(()),
            result => yes(&result?, "/wait/satisfied")?
                .then_some(())
                .ok_or_else(|| RunnerError::NoAnswer("the agent has not ended".to_owned())),
        }
    }
}

/// Whether `error` says that the terminal is no longer there.
fn is_gone(error: &RunnerError) -> bool {
    let gone = [
        "terminal_handle_stale",
        "terminal_gone",
        "terminal_exited",
        "terminal_not_found",
    ];

    matches!(error, RunnerError::Refused { code, .. } if gone.contains(&code.as_str()))
}

/// The value at `place` in `result`, as `read` takes it.
fn value<'a, T>(
    result: &'a Value,
    place: &str,
    read: impl FnOnce(&'a Value) -> Option<T>,
) -> Result<T, RunnerError> {
    let value = result.pointer(place).and_then(read);

    value.ok_or_else(|| RunnerError::NoAnswer(format!("orca gave no {place}: {result}")))
}

fn text(result: &Value, place: &str) -> Result<String, RunnerError> {
    value(result, place, Value::as_str).map(str::to_owned)
}

fn yes(result: &Value, place: &str) -> Result<bool, RunnerError> {
    value(result, place, Value::as_bool)
}

/// The item of the list at `place` whose `key` is `wanted`.
fn find<'a>(
    result: &'a Value,
    place: &str,
    key: &str,
    wanted: &str,
) -> Result<Option<&'a Value>, RunnerError> {
    let mut items = value(result, place, Value::as_array)?.iter();

    Ok(items.find(|item| item.get(key).and_then(Value::as_str) == Some(wanted)))
}

/// An option with its value in one argument, so that a value that starts with `-` is not another option.
fn flag(name: &str, value: impl AsRef<OsStr>) -> OsString {
    let mut flag = OsString::from(name);

    flag.push(value);
    flag
}

/// The option that names `worktree`.
fn in_worktree(worktree: &Path) -> OsString {
    flag("--worktree=path:", worktree)
}

/// Checks what the shell of the terminal would not tell: without its prompt, an agent starts and waits for ever.
async fn check_files(start: Start<'_>) -> Result<(), RunnerError> {
    for file in start.system.into_iter().chain([start.prompt]) {
        let refused = |why: String| RunnerError::Start(format!("{}: {why}", file.display()));

        // The agent reads it from its worktree.
        if !file.is_absolute() {
            return Err(refused("the path is not absolute".to_owned()));
        }

        let text = tokio::fs::read_to_string(file)
            .await
            .map_err(|error| refused(error.to_string()))?;

        if file != start.prompt {
            continue;
        }

        if text.trim().is_empty() {
            return Err(refused("the prompt has no text".to_owned()));
        }

        if text.len() > LONGEST_PROMPT {
            let size = text.len();

            return Err(refused(format!(
                "the prompt has {size} bytes, over {LONGEST_PROMPT}"
            )));
        }
    }

    Ok(())
}

/// What the terminal of an agent runs.
///
/// With `exec`, the terminal ends with the agent. Else a shell would take its place, and run the next message as a
/// command, while Orca still says that the agent runs. `orca agent launch` leaves such a shell. When `exec` itself fails,
/// the shell stays too, hence `exit`.
fn command(start: Start<'_>, tools: &str) -> Result<String, RunnerError> {
    let Agent {
        cli, model, effort, ..
    } = start.agent;
    let program = match cli {
        // Nobody is at its terminal to allow a command.
        Cli::Claude => "claude --permission-mode bypassPermissions",
    };
    let system = match start.system {
        Some(system) => format!(" --append-system-prompt-file {}", quote(system)?),
        None => String::new(),
    };
    // Alone: the other servers of the maintainer may hold the tools that answer an agent.
    let tools = json!({"mcpServers": {"flow": {
        "type": "http",
        "url": tools,
        "headers": {"Authorization": format!("Bearer {}", start.run)},
    }}});
    let tools = quote(tools.to_string())?;
    let (model, prompt) = (quote(model)?, quote(start.prompt)?);

    Ok(format!(
        "exec {program} --model {model} --effort {effort}{system} --strict-mcp-config --mcp-config {tools} \
         -- \"$(cat {prompt})\" || exit 127"
    ))
}

/// `text` as one word of a shell.
fn quote(text: impl AsRef<OsStr>) -> Result<String, RunnerError> {
    let text = text.as_ref();

    // Orca types the command: a line break would end it. And in fish, a `\` is special between quotes.
    let typed = text
        .to_str()
        .filter(|text| !text.contains(|c: char| c.is_control() || c == '\\'));
    let Some(typed) = typed else {
        return Err(RunnerError::Start(format!(
            "{text:?} cannot be typed in a shell"
        )));
    };

    Ok(format!("'{}'", typed.replace('\'', r"'\''")))
}
