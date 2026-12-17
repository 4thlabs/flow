//! What the program of an agent tells flow on its own, in the form of the hooks of Claude Code. It is not a tool: the agent
//! does not see it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

quoll::api! {
    /// What the program of an agent tells flow.
    pub api Hooks = "/hooks";

    /// The turns of the agents. The header `X-Flow-Run` is the name of the run.
    pub group Turns {
        /// A turn of `conversation` ended, in the hooks `Stop` and `StopFailure`.
        POST "/turns/{conversation}"
            => ended(header("X-Flow-Run") run: String, conversation: String, turn: EndedTurn) -> AfterTurn;
    }
}

/// What flow reads of the hooks `Stop` and `StopFailure`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct EndedTurn {
    /// The commands and the subagents that still run. Their end starts a turn.
    pub background_tasks: Vec<Value>,
    /// The turns that the agent has planned.
    pub session_crons: Vec<Value>,
    /// The last words of the agent.
    pub last_assistant_message: Option<String>,
    /// What cut the turn, such as `rate_limit`.
    pub error: Option<String>,
    /// What the API said of it.
    pub error_details: Option<String>,
}

/// What the agent does next: with no key, it stops.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct AfterTurn {
    /// `block` starts another turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    /// What the agent reads then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}
