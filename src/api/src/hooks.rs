//! What the program of an agent tells flow on its own, in its own form, which its harness in flow reads. It is not a tool:
//! the agent does not see it.

use serde_json::Value;

quoll::api! {
    /// What the program of an agent tells flow.
    pub api Hooks = "/hooks";

    /// The turns of the agents. The header `X-Flow-Run` is the name of the run.
    pub group Turns {
        /// A turn of `conversation` ended, as `told` says it. The answer says whether another one begins, and with which
        /// words. Both are in the form of the program.
        POST "/turns/{conversation}"
            => ended(header("X-Flow-Run") run: String, conversation: String, told: Value) -> Value;
    }
}
