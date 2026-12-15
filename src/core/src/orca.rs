//! The agents in Orca: each one runs in a terminal of its own, through the program `orca terminal`.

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
pub struct Terminal(String);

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
    /// flow cannot give it this agent to start. Nothing was asked.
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

    /// Starts an agent, which does its first prompt at once.
    ///
    /// The agent may still fail to start in its terminal, which then ends: see [`Orca::is_running`].
    ///
    /// # Errors
    ///
    /// When one of its files cannot be read, its prompt is empty or too long, or Orca does not open the terminal.
    pub async fn start(&self, start: Start<'_>) -> Result<Terminal, OrcaError> {
        check_files(start).await?;

        let args = [
            flag("--worktree=path:", start.worktree),
            flag("--title=", start.title),
            flag("--command=", command(start)?),
        ];
        let result = self.call("create", &args).await?;
        let handle = result.pointer("/terminal/handle").and_then(Value::as_str);
        let Some(handle) = handle else {
            return Err(no_answer("create", format!("gave no terminal: {result}")));
        };

        Ok(Terminal(handle.to_owned()))
    }

    /// Sends `text` to an agent. One that works reads it without stopping.
    ///
    /// # Errors
    ///
    /// When the agent has ended, or Orca does not take the text.
    pub async fn send(&self, terminal: &Terminal, text: &str) -> Result<(), OrcaError> {
        let args = [terminal.flag(), flag("--text=", text), "--enter".into()];

        self.call("send", &args).await?;
        Ok(())
    }

    /// Whether an agent still runs, at work or not.
    ///
    /// # Errors
    ///
    /// When Orca does not say.
    pub async fn is_running(&self, terminal: &Terminal) -> Result<bool, OrcaError> {
        let result = match self.call("show", &[terminal.flag()]).await {
            Err(error) if error.is_gone() => return Ok(false),
            result => result?,
        };
        let connected = result.pointer("/terminal/connected");

        connected
            .and_then(Value::as_bool)
            .ok_or_else(|| no_answer("show", format!("does not say if it runs: {result}")))
    }

    /// Stops an agent, at work or not, and returns once it has ended. One that has ended already is stopped.
    ///
    /// # Errors
    ///
    /// When Orca does not close its terminal, or the agent has not ended after 30 seconds.
    pub async fn stop(&self, terminal: &Terminal) -> Result<(), OrcaError> {
        for (command, options) in [
            ("close", &["--tab"][..]),
            ("wait", &["--for=exit", "--timeout-ms=30000"]),
        ] {
            let mut args = vec![terminal.flag()];

            args.extend(options.iter().map(OsString::from));

            match self.call(command, &args).await {
                Err(error) if error.is_gone() => return Ok(()),
                result => result?,
            };
        }

        Ok(())
    }

    /// The result of `orca terminal <command> <args>`.
    async fn call(&self, command: &str, args: &[OsString]) -> Result<Value, OrcaError> {
        let mut orca = Command::new(&self.program);

        orca.arg("terminal")
            .arg(command)
            .args(args)
            .arg("--json")
            .stdin(Stdio::null())
            .kill_on_drop(true);

        // When flow itself runs in a terminal of Orca, these would tie the agents to that terminal.
        for (name, _) in std::env::vars_os() {
            if name.as_encoded_bytes().starts_with(b"ORCA_") {
                orca.env_remove(name);
            }
        }

        let output = timeout(TIMEOUT, orca.output())
            .await
            .map_err(|_| no_answer(command, format!("did not end in {TIMEOUT:?}")))?
            .map_err(|error| no_answer(command, format!("did not run: {error}")))?;
        let answer: Answer = serde_json::from_slice(&output.stdout).map_err(|error| {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stderr = stderr.trim();

            no_answer(command, format!("{}, {error}: {stderr}", output.status))
        })?;

        match answer.error {
            Some(Refusal { code, message }) => Err(OrcaError::Refused { code, message }),
            None => Ok(answer.result),
        }
    }
}

impl Terminal {
    fn flag(&self) -> OsString {
        flag("--terminal=", &self.0)
    }
}

impl OrcaError {
    /// Whether Orca no longer knows the terminal. It does so when an agent ends with an error, and may then open a
    /// shell in its tab: that is another terminal, which flow does not know and never types into.
    fn is_gone(&self) -> bool {
        matches!(self, Self::Refused { code, .. } if code == "terminal_handle_stale")
    }
}

impl fmt::Display for OrcaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { code, message } if code == message => write!(f, "orca refused: {code}"),
            Self::Refused { code, message } => write!(f, "orca refused: {code}: {message}"),
            Self::NoAnswer(why) => f.write_str(why),
            Self::Start(why) => write!(f, "the agent cannot start: {why}"),
        }
    }
}

impl Error for OrcaError {}

fn no_answer(command: &str, why: String) -> OrcaError {
    OrcaError::NoAnswer(format!("orca terminal {command} {why}"))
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
