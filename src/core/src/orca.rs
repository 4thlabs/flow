//! The agents in Orca: each one runs in a terminal of its own, through the program `orca`.

use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use tokio::process::Command;
use tokio::time::timeout;

use crate::workflow::{Agent, Cli};

/// The longest that a call of `orca` runs.
const TIMEOUT: Duration = Duration::from_secs(60);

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

/// The program `orca`.
#[derive(Debug, Clone)]
pub struct Orca {
    program: PathBuf,
}

/// An agent to start.
#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    /// The title of its terminal, for the maintainer.
    pub title: &'a str,
    /// The folder it works in, a worktree that Orca knows.
    pub worktree: &'a Path,
    /// The agent, from the workflow.
    pub agent: &'a Agent,
    /// The file of what is added to its system prompt, by its absolute path.
    pub system: Option<&'a Path>,
    /// The file of its first prompt, by its absolute path.
    pub prompt: &'a Path,
}

/// The terminal of an agent. It ends with the agent.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Terminal {
    /// Its name in Orca, which a restart of Orca changes.
    handle: String,
    /// Its place in Orca. A shell may take it after the agent.
    pane: String,
    /// The process that runs in it, the agent.
    incarnation: String,
    /// The worktree, as `orca` takes it.
    worktree: OsString,
}

/// Why Orca did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrcaError {
    /// It said no.
    Refused {
        /// Its name for the refusal, such as `terminal_handle_stale`.
        code: String,
        /// What it says of it.
        message: String,
    },
    /// It gave no answer that flow can read: what was asked may be done or not.
    NoAnswer(String),
    /// The agent did not start.
    Start(String),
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
    /// Calls `program`: `orca`, or its path.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        let program = program.into();

        Self { program }
    }

    /// Starts an agent, and returns once it has begun its first prompt. Its files are no longer read then.
    ///
    /// # Errors
    ///
    /// When one of its files is wrong, or the agent does not begin: it is then stopped. After an
    /// [`OrcaError::NoAnswer`], Orca may have started it all the same.
    pub async fn start(&self, start: Start<'_>) -> Result<Terminal, OrcaError> {
        check_files(start).await?;

        let worktree = flag("--worktree=path:", start.worktree);
        let args = [
            worktree.clone(),
            flag("--title=", start.title),
            flag("--command=", command(start)?),
        ];
        let result = self.call(["terminal", "create"], &args).await?;
        let read = |key: &str| text(&result, &format!("/terminal/{key}"));
        let terminal = Terminal {
            handle: read("handle")?,
            pane: read("paneKey")?,
            incarnation: read("incarnationId")?,
            worktree,
        };

        let Err(why) = self.begun(&terminal).await else {
            return Ok(terminal);
        };
        let stopped = match self.stop(&terminal).await {
            Ok(()) => String::new(),
            Err(error) => format!("; and it may still be there: {error}"),
        };

        Err(OrcaError::Start(format!("{why}{stopped}")))
    }

    /// Sends `text` to an agent. One that works reads it without stopping.
    ///
    /// # Errors
    ///
    /// When the agent has ended, or Orca does not take the text.
    pub async fn send(&self, terminal: &Terminal, text: &str) -> Result<(), OrcaError> {
        let options = [flag("--text=", text), "--enter".into()];
        let result = self.call_in(terminal, "send", &options).await?;

        yes(&result, "/send/accepted")?
            .then_some(())
            .ok_or_else(|| OrcaError::NoAnswer(format!("orca did not take the text: {result}")))
    }

    /// Whether an agent still runs, at work or not.
    ///
    /// # Errors
    ///
    /// When Orca does not say.
    pub async fn is_running(&self, terminal: &Terminal) -> Result<bool, OrcaError> {
        match self.call_in(terminal, "show", &[]).await {
            Err(error) if error.is_gone() => Ok(false),
            result => yes(&result?, "/terminal/connected"),
        }
    }

    /// Stops an agent, at work or not, and returns once it has ended. One that has ended already is stopped.
    ///
    /// # Errors
    ///
    /// When Orca does not close its terminal, or the agent has not ended after 30 seconds.
    pub async fn stop(&self, terminal: &Terminal) -> Result<(), OrcaError> {
        let exit = ["--for=exit".into(), "--timeout-ms=30000".into()];

        match self.call_in(terminal, "close", &["--tab".into()]).await {
            Err(error) if error.is_gone() => return Ok(()),
            result => result?,
        };

        match self.call_in(terminal, "wait", &exit).await {
            Err(error) if error.is_gone() => Ok(()),
            result => yes(&result?, "/wait/satisfied")?
                .then_some(())
                .ok_or_else(|| OrcaError::NoAnswer("the agent has not ended".to_owned())),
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
                let error: OrcaError = error;

                error.to_string()
            }
            Err(_) => format!("it did not begin in {START:?}"),
        };
        let shown = self.call_in(terminal, "show", &[]).await;
        let shown = shown.and_then(|result| text(&result, "/terminal/preview"));

        Err(shown.map_or(why.clone(), |shown| format!("{why}: {shown}")))
    }

    /// The state of the agent of `terminal`, or `None` before it has told Orca any.
    async fn state(&self, terminal: &Terminal) -> Result<Option<String>, OrcaError> {
        let worktree = std::slice::from_ref(&terminal.worktree);
        let result = self.call(["agent", "list"], worktree).await?;
        let agent = find(&result, "/agents", "paneKey", &terminal.pane)?;

        agent.map(|agent| text(agent, "/state")).transpose()
    }

    /// The result of `orca terminal <command>` for `terminal`.
    async fn call_in(
        &self,
        terminal: &Terminal,
        command: &str,
        options: &[OsString],
    ) -> Result<Value, OrcaError> {
        let call = async |handle: &str| {
            let mut args = vec![flag("--terminal=", handle)];

            args.extend_from_slice(options);
            self.call(["terminal", command], &args).await
        };
        let error = match call(&terminal.handle).await {
            Err(error) if error.is_gone() => error,
            result => return result,
        };

        // The handle may be old, and the agent still there. Only its process tells: when it ends with an error, Orca may
        // open a shell at its place, which must never get a message.
        let worktree = std::slice::from_ref(&terminal.worktree);
        let listed = self.call(["terminal", "list"], worktree).await?;
        let incarnation = &terminal.incarnation;

        match find(&listed, "/terminals", "incarnationId", incarnation)? {
            Some(found) => call(&text(found, "/handle")?).await,
            None => Err(error),
        }
    }

    /// The result of `orca <command> <args>`.
    async fn call(&self, command: [&str; 2], args: &[OsString]) -> Result<Value, OrcaError> {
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
            |why: String| OrcaError::NoAnswer(format!("orca {} {why}", command.join(" ")));
        let output = timeout(TIMEOUT, orca.output())
            .await
            .map_err(|_| no_answer(format!("did not end in {TIMEOUT:?}")))?
            .map_err(|error| no_answer(format!("did not run: {error}")))?;
        let answer: Answer = serde_json::from_slice(&output.stdout).map_err(|error| {
            let stderr = String::from_utf8_lossy(&output.stderr);

            no_answer(format!("{}, {error}: {}", output.status, stderr.trim()))
        })?;

        match answer.error {
            Some(Refusal { code, message }) => Err(OrcaError::Refused { code, message }),
            None => Ok(answer.result),
        }
    }
}

impl OrcaError {
    /// Whether Orca says that the terminal is no longer there.
    fn is_gone(&self) -> bool {
        let gone = [
            "terminal_handle_stale",
            "terminal_gone",
            "terminal_exited",
            "terminal_not_found",
        ];

        matches!(self, Self::Refused { code, .. } if gone.contains(&code.as_str()))
    }
}

impl fmt::Display for OrcaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { code, message } if code == message => write!(f, "orca refused: {code}"),
            Self::Refused { code, message } => write!(f, "orca refused: {code}: {message}"),
            Self::NoAnswer(why) => f.write_str(why),
            Self::Start(why) => write!(f, "the agent did not start: {why}"),
        }
    }
}

impl Error for OrcaError {}

/// The value at `place` in `result`, as `read` takes it.
fn value<'a, T>(
    result: &'a Value,
    place: &str,
    read: impl FnOnce(&'a Value) -> Option<T>,
) -> Result<T, OrcaError> {
    let value = result.pointer(place).and_then(read);

    value.ok_or_else(|| OrcaError::NoAnswer(format!("orca gave no {place}: {result}")))
}

fn text(result: &Value, place: &str) -> Result<String, OrcaError> {
    value(result, place, Value::as_str).map(str::to_owned)
}

fn yes(result: &Value, place: &str) -> Result<bool, OrcaError> {
    value(result, place, Value::as_bool)
}

/// The item of the list at `place` whose `key` is `wanted`.
fn find<'a>(
    result: &'a Value,
    place: &str,
    key: &str,
    wanted: &str,
) -> Result<Option<&'a Value>, OrcaError> {
    let mut items = value(result, place, Value::as_array)?.iter();

    Ok(items.find(|item| item.get(key).and_then(Value::as_str) == Some(wanted)))
}

/// An option with its value in one argument, so that a value that starts with `-` is not another option.
fn flag(name: &str, value: impl AsRef<OsStr>) -> OsString {
    let mut flag = OsString::from(name);

    flag.push(value);
    flag
}

/// Checks what the shell of the terminal would not tell: without its prompt, an agent starts and waits for ever.
async fn check_files(start: Start<'_>) -> Result<(), OrcaError> {
    for file in start.system.into_iter().chain([start.prompt]) {
        let refused = |why: String| OrcaError::Start(format!("{}: {why}", file.display()));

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
fn command(start: Start<'_>) -> Result<String, OrcaError> {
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
    let (model, prompt) = (quote(model)?, quote(start.prompt)?);

    Ok(format!(
        "exec {program} --model {model} --effort {effort}{system} \
         -- \"$(cat {prompt})\" || exit 127"
    ))
}

/// `text` as one word of a shell.
fn quote(text: impl AsRef<OsStr>) -> Result<String, OrcaError> {
    let text = text.as_ref();

    // Orca types the command: a line break would end it. And in fish, a `\` is special between quotes.
    let typed = text
        .to_str()
        .filter(|text| !text.contains(|c: char| c.is_control() || c == '\\'));
    let Some(typed) = typed else {
        return Err(OrcaError::Start(format!(
            "{text:?} cannot be typed in a shell"
        )));
    };

    Ok(format!("'{}'", typed.replace('\'', r"'\''")))
}
