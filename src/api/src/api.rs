//! The routes. Each one of `Api` is an MCP tool, whose description is its doc: the agents get those of `Task`, and the
//! maintainer those of the other groups. The doc of the api goes to both. `Page` is what the page of a browser reads.

use crate::{NewRun, Parallel, Report, Run, RunDetail, WorkflowDetail, WorkflowSummary};

/// The header that says the run of an agent, in its calls and in its hooks. flow writes it in the settings of the agent,
/// so the model never writes it.
pub const RUN: &str = "X-Flow-Run";

/// The header that says the conversation of an agent, in its calls. flow writes it in the settings of the agent, as it
/// writes [`RUN`]: a report from another conversation than the one that has the run is refused. Its value is the name
/// as [`encode_conversation`] gives it.
pub const CONVERSATION: &str = "X-Flow-Conversation";

/// The name of a conversation as the value of [`CONVERSATION`], and as one part of the path of a URL: an ASCII letter, a
/// digit, `-` and `_` stay, and every other byte of its UTF-8 is `%` and two hexadecimal digits. A header may hold no
/// other character, and a name holds those of its task.
pub fn encode_conversation(name: &str) -> String {
    let encoded = name.bytes().map(|byte| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    });

    encoded.collect()
}

/// The name of a conversation from what [`encode_conversation`] gives, or `None` when `value` is not such a text: a
/// character that is not kept as it is, a `%` with no two hexadecimal digits, or bytes that are not UTF-8.
pub fn decode_conversation(value: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(value.len());
    let mut rest = value.as_bytes();

    while let [first, after @ ..] = rest {
        let (byte, next) = match (first, after) {
            (b'%', [high, low, next @ ..]) => ((digit(*high)? << 4) | digit(*low)?, next),
            (b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_', _) => (*first, after),
            _ => return None,
        };

        bytes.push(byte);
        rest = next;
    }

    String::from_utf8(bytes).ok()
}

/// The value of a hexadecimal digit, in either case. `u8::from_str_radix` would take a sign too.
fn digit(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|digit| u8::try_from(digit).ok())
}

quoll::api! {
    /// flow takes issues through workflows, with a team of coding agents. The session of the maintainer starts with
    /// `runs_join`, which says how to use it.
    pub api Api = "/api" { Workflows };

    /// What an agent does. The header `X-Flow-Run` is the name of its run, and `X-Flow-Conversation` the name of its
    /// conversation, which flow both writes in its settings: neither is an argument of the tool.
    pub group Task {
        /// Ends your task, or asks the maintainer. When it is refused, mend the report and give it again, unless the
        /// refusal says to send no other.
        POST "/report" => report(
            header("X-Flow-Run") run: String,
            header("X-Flow-Conversation") conversation: String,
            report: Report,
        ) -> String;
    }

    /// What the maintainer does.
    pub group Runs {
        /// Has flow write to your session from now on, when a run asks, is paused or ends: do not poll. A run that ended
        /// waits for the maintainer until `runs_clean`. Call it before
        /// you start a run, and again when `ORCA_TERMINAL_HANDLE` has changed, such as after a restart of Orca. Gives the
        /// runs that wait for the maintainer, the user of your session. Their questions come to you: show each one in
        /// full, and never answer in their place. `body` is your terminal, the value of `ORCA_TERMINAL_HANDLE`.
        POST "/join" => join(terminal: String) -> Vec<String>;
        /// Puts a run in the queue, on an issue or on an instruction, given in its `brief`. It starts as soon as there
        /// is a place, so you can give many at once. Join first, else nobody is told of its questions. A subject can
        /// have several runs: `flow-12`, then `flow-12-2`. For an issue that spans several repositories, start one run
        /// in each, with the same issue, and say in each brief the part that it takes.
        POST "/runs" => start(run: NewRun) -> Run;
        /// How many runs work at once.
        GET "/parallel" => parallel() -> Parallel;
        /// Changes how many runs work at once, from now on and after flow restarts. With no `count`, it is the number of
        /// the settings again. A smaller one stops no run, and 0 only keeps the queue from going on.
        PUT "/parallel?count={count}" => set_parallel(count: Option<u32>) -> Parallel;
        /// Every run, the ended ones too.
        GET "/runs" => list() -> Vec<Run>;
        /// A run, with the last report of its agents and the questions that wait for the maintainer.
        GET "/runs/{run}" => show(run: String) -> RunDetail;
        /// Gives the words of the maintainer to the agent of a run: the answer to its question, or a message while it
        /// works. `body` is the maintainer's words, as they are. A paused run goes on with them when its agent is still
        /// there. Else they are refused, and the run needs `runs_restart`.
        POST "/runs/{run}/say" => say(run: String, words: String) -> Run;
        /// Starts the task of a paused run again, or goes on from its report when the task was done. The agent has a new
        /// conversation: while the one of the task is still there, `runs_say` keeps what it knows. With a `state` of its
        /// workflow, the run goes on at that state instead, with its journal, and does its task there: its agent is
        /// stopped first, when one is at work, asks or is paused, and a run that ended goes back to the queue, at the place
        /// it had in its order, and goes on in its worktree, so in its pull request. `body` is then the maintainer's words, as they are, for the agents: why
        /// the run goes there. Only a stopped run is refused.
        POST "/runs/{run}/restart?state={state}"
            => restart(run: String, state: Option<String>, words: Option<String>) -> Run;
        /// Stops a run and its agents for good, so only when the maintainer says to. Its branch, its worktree and its
        /// pull request stay.
        POST "/runs/{run}/stop" => stop(run: String) -> Run;
        /// The end of a run that ended or was stopped, once the maintainer is done with it: flow removes the worktree that
        /// it made, without force, and the run leaves every list. Its folder, with its journal, is kept in `cleaned/`, in
        /// the folder of the runs. A worktree with changes in no commit stays, and the run with it; a worktree of the
        /// maintainer is never removed. A run that flow could not read is cleaned too, from the worktree that its file
        /// names. Gives the folder where its journal is kept.
        POST "/runs/{run}/clean" => clean(run: String) -> String;
    }
}

quoll::group! {
    /// The workflows, for the maintainer and the page.
    pub group Workflows {
        /// The workflows that a run can take, with what each one is for.
        GET "/workflows" => list() -> Vec<WorkflowSummary>;
        /// A workflow as its files are now: its states, and the ways out of each one, with their guards.
        GET "/workflows/{workflow}" => show(workflow: String) -> WorkflowDetail;
    }
}

quoll::api! {
    /// What the page of flow reads. Its routes only read: flow asks for no password, and a page of any site may send to
    /// it.
    pub api Page = "/api" { Workflows };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_comes_back_as_it_was() {
        for name in ["1-write", "2-révision", "3-校对", "4-a%b", "5-a_b-c", ""] {
            let encoded = encode_conversation(name);

            assert!(encoded.is_ascii(), "{encoded}");
            assert_eq!(decode_conversation(&encoded).as_deref(), Some(name));
        }

        assert_eq!(encode_conversation("2-révision"), "2-r%C3%A9vision");
        assert_eq!(encode_conversation("4-a%b"), "4-a%25b");
    }

    #[test]
    fn a_value_that_no_name_gives_is_refused() {
        for value in [
            "1 write", "1-a%", "1-a%2", "1-a%zz", "1-a%+1", "1-%FF", "1-é",
        ] {
            assert_eq!(decode_conversation(value), None, "{value}");
        }
    }
}
