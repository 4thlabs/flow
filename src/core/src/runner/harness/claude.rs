//! [`Claude`], the program Claude Code: its command, the hooks by which it tells the end of its turns, and the file that
//! it keeps of each conversation.

mod transcript;

use std::path::Path;
use std::time::Duration;

use flow_api::{CONVERSATION, ConversationPart, RUN};
use serde_json::json;
use uuid::Uuid;

use super::{Command, Harness};
use crate::conversation::Reading;
use crate::runner::{RunnerError, Start, encode_conversation};
use crate::workflow::{Agent, Cli};

/// The longest that an agent waits for flow at the end of its turn. flow may be busy with the run, and an
/// answer that comes too late is lost.
const HOOK: Duration = Duration::from_secs(600);

/// Claude Code.
#[derive(Debug, Clone)]
pub struct Claude {
    tools: String,
    turns: String,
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

    fn read(
        &self,
        worktree: &Path,
        id: Uuid,
        reading: Reading,
    ) -> Result<ConversationPart, RunnerError> {
        transcript::read(worktree, id, reading)
    }
}
