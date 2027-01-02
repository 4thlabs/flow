//! [`Orca`], the host of the agents in Orca: each one runs in a terminal of its own, through the program `orca`.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::time::timeout;

use crate::orca::{
    Program, TIMEOUT, find, flag, in_worktree, is_gone, is_worktree_gone, text, value, yes,
};
use crate::runner::{Command, Host, Launch, RunnerError};

/// The time that one wait for the end of an agent lasts, before the next one.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The longest before an agent has taken its first prompt.
const START: Duration = Duration::from_secs(60);

/// The time between two looks at an agent that starts.
const LOOK: Duration = Duration::from_millis(250);

/// The longest prompt, in bytes. The agent gets it in one argument, and Linux takes none over 128 KiB.
const LONGEST_PROMPT: u64 = 120 * 1024;

/// The host that starts each agent in a terminal of Orca. Each worktree must be one that Orca knows.
#[derive(Debug, Clone)]
pub struct Orca {
    program: Program,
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

impl Orca {
    /// Calls `program`: `orca`, or its path.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: Program(program.into()),
        }
    }

    /// Waits until the agent of `terminal` has taken its first prompt: before, Orca takes a message to it, and the agent
    /// never gets it. Else says why, with what its terminal shows.
    async fn begun(&self, terminal: &Terminal) -> Result<(), String> {
        let begins = async {
            loop {
                let agent = self.agent(terminal).await?;
                let state = agent
                    .as_ref()
                    .map(|agent| text(agent, "/state"))
                    .transpose()?;
                let last = agent
                    .as_ref()
                    .and_then(|agent| agent.get("lastAssistantMessage"));

                match (state.as_deref(), last.and_then(Value::as_str)) {
                    // With a last message, its first turn ended between two looks.
                    (Some("working"), _) | (Some("done"), Some(_)) => return Ok(None),
                    // Orca lists nothing before the program tells it that it is there, and `done` from then until it has
                    // taken its prompt. It may end meanwhile, and Orca may keep its row.
                    (None | Some("done"), None) => {
                        if !self.is_running(terminal).await? {
                            return Ok(Some("it ended at once"));
                        }

                        tokio::time::sleep(LOOK).await;
                    }
                    // Such as whether it can trust the folder, when the program was never opened in the repository.
                    _ => return Ok(Some("it asks something in its terminal")),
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

    /// What Orca lists of the agent of `terminal`, or `None` before it has told Orca any state.
    async fn agent(&self, terminal: &Terminal) -> Result<Option<Value>, RunnerError> {
        let worktree = [in_worktree(&terminal.worktree)];
        let result = self.program.call(["agent", "list"], &worktree).await?;

        Ok(find(&result, "/agents", "paneKey", &terminal.pane)?.cloned())
    }

    /// The state of the agent of `terminal`, or `None` before it has told Orca any.
    async fn state(&self, terminal: &Terminal) -> Result<Option<String>, RunnerError> {
        let agent = self.agent(terminal).await?;

        agent.map(|agent| text(&agent, "/state")).transpose()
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
            self.program
                .call_for(limit, ["terminal", command], &args)
                .await
        };
        let error = match call(&terminal.handle).await {
            Err(error) if is_gone(&error) => error,
            result => return result,
        };

        // The handle may be old, and the agent still there. Only its process tells: when it ends with an error, Orca may
        // open a shell at its place, which must never get a message.
        let worktree = [in_worktree(&terminal.worktree)];
        let listed = self.program.call(["terminal", "list"], &worktree).await?;
        let incarnation = &terminal.incarnation;

        match find(&listed, "/terminals", "incarnationId", incarnation)? {
            Some(found) => call(&text(found, "/handle")?).await,
            None => Err(error),
        }
    }
}

impl Host for Orca {
    type Session = Terminal;

    async fn start(&self, launch: Launch<'_>) -> Result<Terminal, RunnerError> {
        check_size(launch.prompt).await?;

        // The name of the conversation finds the agent again, when flow stops before Orca has told its terminal.
        let args = [
            in_worktree(launch.worktree),
            flag(
                "--title=",
                format!("{} ({})", launch.title, launch.conversation),
            ),
            flag("--command=", command(launch)?),
        ];
        let result = self.program.call(["terminal", "create"], &args).await?;
        let read = |key: &str| text(&result, &format!("/terminal/{key}"));
        let terminal = Terminal {
            handle: read("handle")?,
            pane: read("paneKey")?,
            incarnation: read("incarnationId")?,
            worktree: launch.worktree.to_owned(),
        };

        let Err(why) = self.begun(&terminal).await else {
            return Ok(terminal);
        };

        // A start error says that the agent does not run.
        match self.stop(&terminal).await {
            Ok(()) => Err(RunnerError::Start(why)),
            Err(error) => Err(RunnerError::NoAnswer(format!(
                "the agent did not start: {why}; and it may still be there: {error}"
            ))),
        }
    }

    /// A worktree that is gone has no agent: Orca no longer knows it, and refuses to list its terminals.
    async fn find(
        &self,
        worktree: &Path,
        conversation: &str,
    ) -> Result<Option<Terminal>, RunnerError> {
        let listed = match self
            .program
            .call(["terminal", "list"], &[in_worktree(worktree)])
            .await
        {
            Err(error) if is_worktree_gone(&error, worktree) => return Ok(None),
            listed => listed?,
        };
        let terminals = value(&listed, "/terminals", Value::as_array)?;
        // The ` (` before the name keeps `23-x` from matching `123-x`.
        let end = format!(" ({conversation})");
        // An agent that ended has no process, and is no longer connected.
        let is_its_agent = |terminal: &&Value| {
            let title = terminal.get("title").and_then(Value::as_str);

            title.is_some_and(|title| title.ends_with(&end))
                && terminal.get("connected").and_then(Value::as_bool) == Some(true)
                && terminal.get("incarnationId").is_some_and(Value::is_string)
        };
        let Some(found) = terminals.iter().find(is_its_agent) else {
            return Ok(None);
        };

        Ok(Some(Terminal {
            handle: text(found, "/handle")?,
            // As `paneKey`, which `orca agent list` gives.
            pane: format!("{}:{}", text(found, "/tabId")?, text(found, "/leafId")?),
            incarnation: text(found, "/incarnationId")?,
            worktree: worktree.to_owned(),
        }))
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

    async fn is_at_rest(&self, terminal: &Terminal) -> Result<bool, RunnerError> {
        let state = self.state(terminal).await?;
        let state = state
            .ok_or_else(|| RunnerError::NoAnswer("orca does not list the agent".to_owned()))?;

        // Orca says `working` while a command of the agent runs in the background.
        Ok(state == "done")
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

/// What the terminal of an agent runs.
///
/// With `exec`, the terminal ends with the agent. Else a shell would take its place, and run the next message as a
/// command, while Orca still says that the agent runs. `orca agent launch` leaves such a shell. When `exec` itself fails,
/// the shell stays too, hence `exit`.
fn command(launch: Launch<'_>) -> Result<String, RunnerError> {
    let Command { program, args } = launch.command;
    let mut words = vec![quote(program)?];

    for arg in args {
        words.push(quote(arg)?);
    }

    Ok(format!(
        "exec {} \"$(cat {})\" || exit 127",
        words.join(" "),
        quote(launch.prompt)?
    ))
}

/// Refuses a prompt that Linux would not take in one argument.
async fn check_size(prompt: &Path) -> Result<(), RunnerError> {
    let refused = |why: String| RunnerError::Start(format!("{}: {why}", prompt.display()));
    let size = tokio::fs::metadata(prompt)
        .await
        .map_err(|error| refused(error.to_string()))?
        .len();

    match size > LONGEST_PROMPT {
        true => Err(refused(format!(
            "the prompt has {size} bytes, over {LONGEST_PROMPT}"
        ))),
        false => Ok(()),
    }
}

/// `text` as one word of a shell. One that no shell changes stays as it is.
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

    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_=,./:".contains(c);

    if !typed.is_empty() && typed.chars().all(is_plain) {
        return Ok(typed.to_owned());
    }

    Ok(format!("'{}'", typed.replace('\'', r"'\''")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_quoted_when_a_shell_may_change_it() {
        for (word, quoted) in [
            ("--tools=A,B_c", "--tools=A,B_c"),
            ("http://127.0.0.1:9/mcp", "http://127.0.0.1:9/mcp"),
            ("claude-opus-5-6[1m]", "'claude-opus-5-6[1m]'"),
            ("it's", r"'it'\''s'"),
            ("é", "'é'"),
            ("", "''"),
        ] {
            assert_eq!(quote(word).as_deref(), Ok(quoted));
        }

        quote("a\nb").expect_err("a line break");
    }
}
