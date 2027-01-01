//! [`Orca`], the runner of the agents in Orca: each one runs in a terminal of its own, through the program `orca`.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::Duration;

use flow_api::{CONVERSATION, ConversationPart, RUN};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::timeout;
use uuid::Uuid;

use super::{Runner, RunnerError, Start, encode_conversation, transcript};
use crate::conversation::Reading;
use crate::git::{self, GitError};
use crate::orca::{Program, TIMEOUT, find, flag, is_gone, text, value, yes};
use crate::workflow::{Agent, Cli};

/// The time that one wait for the end of an agent lasts, before the next one.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The longest that Orca takes to make a worktree: one that comes later is there, and flow does not know it.
const CREATE: Duration = Duration::from_secs(5 * 60);

/// The longest before an agent has taken its first prompt.
const START: Duration = Duration::from_secs(60);

/// The longest that an agent waits for flow at the end of its turn. flow may be busy with the run, for some calls of Orca,
/// and an answer that comes too late is lost.
const HOOK: Duration = Duration::from_secs(600);

/// The time between two looks at an agent that starts.
const LOOK: Duration = Duration::from_millis(250);

/// The longest prompt, in bytes. The agent gets it in one argument, and Linux takes none over 128 KiB.
const LONGEST_PROMPT: usize = 120 * 1024;

/// The runner that starts each agent in a terminal of Orca. Each worktree must be one that Orca knows.
#[derive(Debug, Clone)]
pub struct Orca {
    program: Program,
    tools: String,
    turns: String,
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
    /// Calls `program`: `orca`, or its path. The agents get their tools of flow at the URL `tools`, by MCP.
    /// Their program tells the end of their turns at the URL `turns`, followed by `/` and the name of the conversation.
    pub fn new(
        program: impl Into<PathBuf>,
        tools: impl Into<String>,
        turns: impl Into<String>,
    ) -> Self {
        Self {
            program: Program(program.into()),
            tools: tools.into(),
            turns: turns.into(),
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
                    // Orca lists nothing before its SessionStart, and `done` from it until it has taken its prompt. It
                    // may end meanwhile, and Orca may keep its row.
                    (None | Some("done"), None) => {
                        if !self.is_running(terminal).await? {
                            return Ok(Some("it ended at once"));
                        }

                        tokio::time::sleep(LOOK).await;
                    }
                    // Such as whether it can trust the folder, when Claude was never opened in the repository.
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

impl Runner for Orca {
    type Session = Terminal;

    async fn make_worktree(&self, repo: &str, name: &str) -> Result<PathBuf, RunnerError> {
        let refused = |why: String| RunnerError::Refused {
            code: "no_worktree".to_owned(),
            message: why,
        };
        let listed = self.program.call(["project", "setups"], &[]).await?;
        let setups: Vec<&Value> = value(&listed, "/setups", Value::as_array)?
            .iter()
            .filter(|setup| is_of(setup, repo))
            .collect();
        let [setup] = setups[..] else {
            let count = setups.len();

            return Err(refused(format!(
                "Orca has {count} repositories {repo} on this machine, and flow needs one"
            )));
        };

        // Orca starts from what the repository knew of its main branch, which may be old.
        git::fetch(Path::new(&text(setup, "/path")?))
            .await
            .map_err(|GitError(why)| refused(why))?;

        let args = [
            flag("--repo=id:", text(setup, "/repoId")?),
            flag("--name=", name),
            flag("--branch=", name),
            "--no-parent".into(),
        ];
        let made = self
            .program
            .call_for(CREATE, ["worktree", "create"], &args)
            .await?;

        Ok(text(&made, "/worktree/path")?.into())
    }

    async fn remove_worktree(&self, worktree: &Path) -> Result<(), RunnerError> {
        // Orca removes the branch when it is in what the repository knows of main. One that stays is no failure.
        if let Err(GitError(why)) = git::fetch(worktree).await {
            tracing::warn!("{why}");
        }

        let args = [in_worktree(worktree), "--delete-branch".into()];

        match self.program.call(["worktree", "rm"], &args).await {
            Err(error) if is_worktree_gone(&error, worktree) => Ok(()),
            result => result.map(drop),
        }
    }

    async fn start(&self, start: Start<'_>) -> Result<Terminal, RunnerError> {
        check_files(start).await?;

        // The name of the conversation finds the agent again, when flow stops before Orca has told its terminal.
        let args = [
            in_worktree(start.worktree),
            flag(
                "--title=",
                format!("{} ({})", start.title, start.conversation),
            ),
            flag("--command=", command(start, &self.tools, &self.turns)?),
        ];
        let result = self.program.call(["terminal", "create"], &args).await?;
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

    async fn read(
        &self,
        worktree: &Path,
        id: Uuid,
        reading: Reading,
    ) -> Result<ConversationPart, RunnerError> {
        transcript::read(worktree, id, reading).await
    }
}

/// Whether `setup`, a project of Orca, is the repository `repo` on this machine. Its id is `github:4thlabs/flow`, or
/// `git:forge.example.com/4thlabs/flow` for another forge.
fn is_of(setup: &Value, repo: &str) -> bool {
    let read = |key: &str| setup.get(key).and_then(Value::as_str).unwrap_or_default();
    let id = read("projectId").to_ascii_lowercase();
    let repo = repo.to_ascii_lowercase();

    read("hostId") == "local"
        && id
            .strip_suffix(&repo)
            .is_some_and(|start| start.ends_with([':', '/']))
}

/// Whether `error` refuses `worktree` as Orca does not know it, and it is gone from the disk: then nothing is in it.
fn is_worktree_gone(error: &RunnerError, worktree: &Path) -> bool {
    matches!(error, RunnerError::Refused { code, .. } if code == "selector_not_found")
        && !worktree.exists()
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
fn command(start: Start<'_>, tools: &str, turns: &str) -> Result<String, RunnerError> {
    let Agent {
        cli, model, effort, ..
    } = start.agent;
    let program = match cli {
        // Nobody is at its terminal, to allow a command or to answer a dialog: without these tools, it asks by its report.
        // A rule in its prompt is not enough: the first real run opened a dialog, and flow took it for an agent at work.
        Cli::Claude => {
            "claude --permission-mode bypassPermissions --disallowedTools=AskUserQuestion,EnterPlanMode"
        }
    };
    let system = match start.system {
        Some(system) => format!(" --append-system-prompt-file {}", quote(system)?),
        None => String::new(),
    };
    // Alone: the other servers of the maintainer may hold the tools that answer an agent.
    // The hook has its conversation in its URL.
    let conversation = encode_conversation(start.conversation);
    let headers = json!({RUN: start.run});
    let named = json!({RUN: start.run, CONVERSATION: conversation});
    let tools = json!({"mcpServers": {"flow": {"type": "http", "url": tools, "headers": named}}});
    let hook = json!([{"hooks": [{
        "type": "http",
        "url": format!("{turns}/{conversation}"),
        "headers": headers,
        "timeout": HOOK.as_secs(),
    }]}]);
    let settings = json!({"hooks": {"Stop": hook, "StopFailure": hook}});
    let settings = quote(settings.to_string())?;
    let tools = quote(tools.to_string())?;
    let (model, prompt) = (quote(model)?, quote(start.prompt)?);
    // Claude keeps the conversation under this id, and takes it again from there.
    let id = match start.resume {
        true => format!("--resume {}", start.id),
        false => format!("--session-id {}", start.id),
    };

    Ok(format!(
        "exec {program} --model {model} --effort {effort}{system} --settings {settings} --strict-mcp-config \
         --mcp-config {tools} {id} -- \"$(cat {prompt})\" || exit 127"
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
