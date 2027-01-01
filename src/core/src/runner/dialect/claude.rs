//! Claude Code: the words of its command line, which both runners give it, and its stream of JSON lines, which the
//! process runner speaks.

use std::ffi::OsString;
use std::time::Duration;

use flow_api::{CONVERSATION, RUN};
use serde_json::{Value, json};

use super::{Dialect, Event};
use crate::runner::{RunnerError, Start, encode_conversation};

/// The longest that an agent waits for flow at the end of its turn. flow may be busy with the run, for some calls of Orca,
/// and an answer that comes too late is lost.
const HOOK: Duration = Duration::from_secs(600);

/// What Claude writes on its errors when it has no conversation of the id of `--resume`, before the id.
const NO_CONVERSATION: &str = "No conversation found with session ID";

/// The program.
pub(crate) const PROGRAM: &str = "claude";

/// Claude Code, as the process runner speaks to it: its prompts on its input, and its events on its output, each a line
/// of JSON.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Claude;

/// The options of `claude` for `start`, after its name and before its prompt, for both runners. The agent reaches flow
/// at the URL `tools`, and tells the end of its turns at the URL `turns`, followed by `/` and the name of the
/// conversation: its hooks `Stop` and `StopFailure` do, which flow adds to those of the user.
pub(crate) fn options(start: &Start<'_>, tools: &str, turns: &str) -> Vec<OsString> {
    // Nobody is there to allow a command or to answer a dialog: without these tools, it asks by its report. A rule in its
    // prompt is not enough: the first real run opened a dialog, and flow took it for an agent at work.
    let mut options: Vec<OsString> = [
        "--permission-mode",
        "bypassPermissions",
        "--disallowedTools=AskUserQuestion,EnterPlanMode",
        "--model",
    ]
    .map(OsString::from)
    .into();

    options.push(start.agent.model.clone().into());
    options.push("--effort".into());
    options.push(start.agent.effort.to_string().into());

    if let Some(system) = start.system {
        options.push("--append-system-prompt-file".into());
        options.push(system.into());
    }

    // Alone: the other servers of the user may hold the tools that answer an agent. The hook has its conversation in its
    // URL.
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
    // Claude keeps the conversation under this id, and takes it again from there.
    let id = match start.resume {
        true => "--resume",
        false => "--session-id",
    };

    options.extend::<[OsString; 7]>([
        "--settings".into(),
        settings.to_string().into(),
        "--strict-mcp-config".into(),
        "--mcp-config".into(),
        tools.to_string().into(),
        id.into(),
        start.id.to_string().into(),
    ]);
    options
}

impl Dialect for Claude {
    // Its prompts come on its input, whatever their length: an argument has a limit. `--verbose` is what has `-p` write
    // each event.
    fn command(
        &self,
        start: &Start<'_>,
        tools: &str,
        turns: &str,
    ) -> Result<(OsString, Vec<OsString>), RunnerError> {
        let mut args: Vec<OsString> = [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
        ]
        .map(OsString::from)
        .into();

        args.extend(options(start, tools, turns));
        Ok((PROGRAM.into(), args))
    }

    fn message(&self, text: &str) -> String {
        let message = json!({
            "type": "user",
            "message": {"role": "user", "content": [{"type": "text", "text": text}]},
        });

        format!("{message}\n")
    }

    fn read(&self, line: &[u8]) -> Event {
        let Ok(event) = serde_json::from_slice::<Value>(line) else {
            return Event::Other;
        };
        let text = |key: &str| event.get(key).and_then(Value::as_str);

        match (text("type"), text("subtype")) {
            (Some("system"), Some("init")) => {
                let servers = event.get("mcp_servers").and_then(Value::as_array);
                let failed = servers
                    .into_iter()
                    .flatten()
                    .filter_map(|server| {
                        let name = server.get("name")?.as_str()?;
                        let status = server.get("status")?.as_str()?;

                        // One that is still pending may start in its turn.
                        (status != "connected" && status != "pending")
                            .then(|| (name.to_owned(), status.to_owned()))
                    })
                    .collect();

                Event::Started {
                    failed,
                    key: text("apiKeySource").map(str::to_owned),
                }
            }
            (Some("system"), Some("api_retry")) => {
                let error = event.get("error").map_or_else(String::new, said);

                Event::Failed(format!(
                    "a call of the API failed, and is tried again: {error}"
                ))
            }
            // It ends before its `system/init`, and says it on its errors too.
            (Some("result"), _)
                if text("startup_failure_reason") == Some("resume_target_not_found") =>
            {
                let errors = event.get("errors").and_then(Value::as_array);
                let why: Vec<String> = errors.into_iter().flatten().map(said).collect();

                Event::NoConversation(why.join("; "))
            }
            (Some("result"), subtype) => {
                let is_error = event.get("is_error").and_then(Value::as_bool) == Some(true);
                let why = event
                    .get("result")
                    .or_else(|| event.get("errors"))
                    .map(said)
                    .or_else(|| subtype.map(str::to_owned));

                Event::TurnEnded(why.filter(|_| is_error))
            }
            _ => Event::Other,
        }
    }

    fn has_no_conversation(&self, errors: &str) -> bool {
        errors.contains(NO_CONVERSATION)
    }
}

/// `value` as a text: itself when it is one, else its JSON.
fn said(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        value => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_claude_says_its_event() {
        let init = br#"{"type":"system","subtype":"init","apiKeySource":"none","mcp_servers":[{"name":"flow","status":"connected"},{"name":"x","status":"failed"},{"name":"y","status":"pending"}]}"#;

        assert_eq!(
            Claude.read(init),
            Event::Started {
                failed: vec![("x".to_owned(), "failed".to_owned())],
                key: Some("none".to_owned()),
            }
        );
        assert_eq!(
            Claude.read(
                br#"{"type":"result","subtype":"success","is_error":false,"result":"Done."}"#
            ),
            Event::TurnEnded(None)
        );
        assert_eq!(
            Claude.read(br#"{"type":"result","subtype":"success","is_error":true,"result":"Limit reached"}"#),
            Event::TurnEnded(Some("Limit reached".to_owned()))
        );
        assert_eq!(
            Claude.read(br#"{"type":"result","subtype":"error_during_execution","is_error":true}"#),
            Event::TurnEnded(Some("error_during_execution".to_owned()))
        );
        // As Claude 2.1.358 writes it, for `--resume` of an id that it does not have.
        assert_eq!(
            Claude.read(br#"{"type":"result","subtype":"error_during_execution","is_error":true,"num_turns":0,"errors":["No conversation found with session ID: cdae11ed-f51e-43d8-b428-65710f511c5f"],"startup_failure_reason":"resume_target_not_found"}"#),
            Event::NoConversation(
                "No conversation found with session ID: cdae11ed-f51e-43d8-b428-65710f511c5f".to_owned()
            )
        );
        assert!(Claude.has_no_conversation(
            "x / No conversation found with session ID: cdae11ed-f51e-43d8-b428-65710f511c5f"
        ));
        assert!(!Claude.has_no_conversation("Error: the API is down"));
        assert_eq!(
            Claude.read(br#"{"type":"system","subtype":"api_retry","attempt":1,"error":{"type":"overloaded_error"}}"#),
            Event::Failed(
                r#"a call of the API failed, and is tried again: {"type":"overloaded_error"}"#.to_owned()
            )
        );

        for other in [
            &br#"{"type":"assistant","message":{}}"#[..],
            b"not JSON",
            b"",
        ] {
            assert_eq!(Claude.read(other), Event::Other);
        }
    }

    #[test]
    fn a_message_is_one_line() {
        let message = Claude.message("a\nb \"c\"");
        let (line, end) = message.split_at(message.len() - 1);

        assert_eq!(end, "\n");
        assert!(!line.contains('\n'));

        let read: Value = serde_json::from_str(line).expect("JSON");

        assert_eq!(read["message"]["content"][0]["text"], "a\nb \"c\"");
        assert_eq!(read["type"], "user");
    }
}
