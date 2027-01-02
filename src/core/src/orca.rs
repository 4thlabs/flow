//! The program `orca`: how flow calls it, and reads its answers.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use tokio::process::Command;
use tokio::time::timeout;

use crate::runner::RunnerError;

/// The longest that a call of `orca` runs.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(60);

/// What ties `orca` to the terminal that it is called from: the shells of the user do not get it either.
pub(crate) const CALLER: [&str; 5] = [
    "ORCA_TERMINAL_HANDLE",
    "ORCA_PANE_KEY",
    "ORCA_TAB_ID",
    "ORCA_WORKTREE_ID",
    "ORCA_WORKSPACE_ID",
];

/// The program: `orca`, or its path.
#[derive(Debug, Clone)]
pub(crate) struct Program(pub(crate) PathBuf);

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

impl Program {
    /// The result of `orca <command> <args>`.
    pub(crate) async fn call(
        &self,
        command: [&str; 2],
        args: &[OsString],
    ) -> Result<Value, RunnerError> {
        self.call_for(TIMEOUT, command, args).await
    }

    /// As [`Self::call`], for a call that runs `limit` at most.
    pub(crate) async fn call_for(
        &self,
        limit: Duration,
        command: [&str; 2],
        args: &[OsString],
    ) -> Result<Value, RunnerError> {
        let mut orca = Command::new(&self.0);

        orca.args(command)
            .args(args)
            .arg("--json")
            .stdin(Stdio::null())
            .kill_on_drop(true);

        for name in CALLER {
            orca.env_remove(name);
        }

        let no_answer =
            |why: String| RunnerError::NoAnswer(format!("orca {} {why}", command.join(" ")));
        let output = timeout(limit, orca.output())
            .await
            .map_err(|_| no_answer(format!("did not end in {limit:?}")))?
            .map_err(|error| no_answer(format!("did not run: {error}")))?;
        let answer: Answer = serde_json::from_slice(&output.stdout).map_err(|error| {
            let stderr = String::from_utf8_lossy(&output.stderr);

            no_answer(format!("{}, {error}: {}", output.status, stderr.trim()))
        })?;

        match answer.error {
            Some(Refusal { code, message }) => Err(RunnerError::Refused { code, message }),
            None => Ok(answer.result),
        }
    }
}

/// Whether `error` says that the terminal is no longer there.
pub(crate) fn is_gone(error: &RunnerError) -> bool {
    let gone = [
        "terminal_handle_stale",
        "terminal_gone",
        "terminal_exited",
        "terminal_not_found",
    ];

    matches!(error, RunnerError::Refused { code, .. } if gone.contains(&code.as_str()))
}

/// Whether `error` refuses `worktree` as Orca does not know it, and it is gone from the disk: then nothing is in it.
pub(crate) fn is_worktree_gone(error: &RunnerError, worktree: &Path) -> bool {
    matches!(error, RunnerError::Refused { code, .. } if code == "selector_not_found")
        && !worktree.exists()
}

/// The option that names `worktree`.
pub(crate) fn in_worktree(worktree: &Path) -> OsString {
    flag("--worktree=path:", worktree)
}

/// The value at `place` in `result`, as `read` takes it.
pub(crate) fn value<'a, T>(
    result: &'a Value,
    place: &str,
    read: impl FnOnce(&'a Value) -> Option<T>,
) -> Result<T, RunnerError> {
    let value = result.pointer(place).and_then(read);

    value.ok_or_else(|| RunnerError::NoAnswer(format!("orca gave no {place}: {result}")))
}

pub(crate) fn text(result: &Value, place: &str) -> Result<String, RunnerError> {
    value(result, place, Value::as_str).map(str::to_owned)
}

pub(crate) fn yes(result: &Value, place: &str) -> Result<bool, RunnerError> {
    value(result, place, Value::as_bool)
}

/// The item of the list at `place` whose `key` is `wanted`.
pub(crate) fn find<'a>(
    result: &'a Value,
    place: &str,
    key: &str,
    wanted: &str,
) -> Result<Option<&'a Value>, RunnerError> {
    let mut items = value(result, place, Value::as_array)?.iter();

    Ok(items.find(|item| item.get(key).and_then(Value::as_str) == Some(wanted)))
}

/// An option with its value in one argument, so that a value that starts with `-` is not another option.
pub(crate) fn flag(name: &str, value: impl AsRef<OsStr>) -> OsString {
    let mut flag = OsString::from(name);

    flag.push(value);
    flag
}
