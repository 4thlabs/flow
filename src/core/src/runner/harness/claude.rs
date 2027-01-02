//! [`Claude`], the program Claude Code: its command, the hooks by which it tells the end of its turns, and the file that
//! it keeps of each conversation.

mod transcript;

use std::path::Path;
use std::time::Duration;

use flow_api::{CONVERSATION, ConversationPart, RUN};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{Command, Harness};
use crate::conversation::Reading;
use crate::runner::{RunnerError, Start, encode_conversation};
use crate::turns::Turn;
use crate::workflow::{Agent, Cli};

/// The longest that an agent waits for flow at the end of its turn. flow may be busy with the run, and an
/// answer that comes too late is lost.
const HOOK: Duration = Duration::from_secs(600);

/// The most characters of the last words of an agent, or of an error, that the maintainer reads.
const LONGEST: usize = 1000;

/// Claude Code.
#[derive(Debug, Clone)]
pub struct Claude {
    tools: String,
    turns: String,
}

/// What flow reads of the hooks `Stop` and `StopFailure`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct EndedTurn {
    /// The commands and the subagents that still run. Their end starts a turn.
    background_tasks: Vec<Value>,
    /// The turns that the agent has planned.
    session_crons: Vec<Value>,
    /// The last words of the agent.
    last_assistant_message: Option<String>,
    /// What cut the turn, such as `rate_limit`.
    error: Option<String>,
    /// What the API said of it.
    error_details: Option<String>,
}

impl Claude {
    /// The agents get their tools of flow at the URL `tools`, by MCP. Their program tells the end of their turns at the
    /// URL `turns`, followed by `/` and the name of the conversation.
    pub fn new(tools: impl Into<String>, turns: impl Into<String>) -> Self {
        Self {
            tools: tools.into(),
            turns: turns.into(),
        }
    }
}

impl Harness for Claude {
    fn command(&self, start: &Start<'_>) -> Command {
        let Agent {
            cli, model, effort, ..
        } = start.agent;
        // Nobody is there to allow a command or to answer a dialog: without these tools, it asks by its report.
        // A rule in its prompt is not enough: the first real run opened a dialog, and flow took it for an agent at work.
        let (program, unattended) = match cli {
            Cli::Claude => (
                "claude",
                [
                    "--permission-mode",
                    "bypassPermissions",
                    "--disallowedTools=AskUserQuestion,EnterPlanMode",
                ],
            ),
        };
        // Alone: the other servers of the user may hold the tools that answer an agent.
        // The hook has its conversation in its URL.
        let conversation = encode_conversation(start.conversation);
        let headers = json!({RUN: start.run});
        let named = json!({RUN: start.run, CONVERSATION: conversation});
        let tools =
            json!({"mcpServers": {"flow": {"type": "http", "url": self.tools, "headers": named}}});
        let hook = json!([{"hooks": [{
            "type": "http",
            "url": format!("{}/{conversation}", self.turns),
            "headers": headers,
            "timeout": HOOK.as_secs(),
        }]}]);
        let settings = json!({"hooks": {"Stop": hook, "StopFailure": hook}});
        // Claude keeps the conversation under this id, and takes it again from there.
        let id = match start.resume {
            true => "--resume",
            false => "--session-id",
        };

        let mut args: Vec<_> = unattended.map(Into::into).into();

        args.extend(["--model".into(), model.into()]);
        args.extend(["--effort".into(), effort.to_string().into()]);

        if let Some(system) = start.system {
            args.extend(["--append-system-prompt-file".into(), system.into()]);
        }

        args.extend(["--settings".into(), settings.to_string().into()]);
        args.push("--strict-mcp-config".into());
        args.extend(["--mcp-config".into(), tools.to_string().into()]);
        args.extend([id.into(), start.id.to_string().into()]);
        // The prompt comes next, and may start with `-`.
        args.push("--".into());

        Command { program, args }
    }

    fn turn(&self, told: Value) -> Result<Turn, serde_json::Error> {
        serde_json::from_value(told).map(read)
    }

    fn answer(&self, words: Option<String>) -> Value {
        match words {
            // `block` starts another turn, in which the agent reads the reason.
            Some(words) => json!({"decision": "block", "reason": words}),
            None => json!({}),
        }
    }

    fn read(
        &self,
        worktree: &Path,
        id: Uuid,
        reading: Reading,
    ) -> Result<ConversationPart, RunnerError> {
        transcript::read(worktree, id, reading)
    }
}

fn read(turn: EndedTurn) -> Turn {
    if let Some(error) = turn.error {
        let details = turn.error_details.map(|details| format!(": {details}"));

        return Turn::Cut {
            why: shortened(error + &details.unwrap_or_default()),
        };
    }

    if !turn.background_tasks.is_empty() || !turn.session_crons.is_empty() {
        return Turn::Waits;
    }

    Turn::Over {
        words: shortened(turn.last_assistant_message.unwrap_or_default()),
    }
}

fn shortened(text: String) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_a_turn_is_read_and_answered() {
        let claude = Claude::new("", "");
        let over = |words: &str| Turn::Over {
            words: words.to_owned(),
        };
        let cut = |why: &str| Turn::Cut {
            why: why.to_owned(),
        };

        for (told, turn) in [
            (json!({"background_tasks": [{"id": "a"}]}), Turn::Waits),
            (json!({"session_crons": [{"id": "a"}]}), Turn::Waits),
            (
                json!({"last_assistant_message": "It is so.", "background_tasks": [], "other": 1}),
                over("It is so."),
            ),
            (json!({}), over("")),
            (
                json!({"error": "rate_limit", "error_details": "429", "background_tasks": [1]}),
                cut("rate_limit: 429"),
            ),
        ] {
            assert_eq!(claude.turn(told).expect("its form"), turn);
        }

        claude.turn(json!("x")).expect_err("no object");
        assert_eq!(
            claude.answer(Some("Go on.".to_owned())),
            json!({"decision": "block", "reason": "Go on."})
        );
        assert_eq!(claude.answer(None), json!({}));
    }
}
