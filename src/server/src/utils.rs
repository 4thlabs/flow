//! What the handlers share.

use flow_core::journal;
use flow_core::run::RunError;
use http::StatusCode;
use quoll::{Error, Result};

/// Does `work` to its end, even when the caller hangs up: a run left halfway may have an agent that it does not know.
pub(crate) async fn to_its_end<T: Send + 'static>(
    work: impl Future<Output = Result<T>> + Send + 'static,
) -> Result<T> {
    tokio::spawn(work).await.map_err(Error::internal)?
}

/// The answer to what a run did not do. It says why: who calls is on this machine, and must know.
pub(crate) fn refused(error: RunError) -> Error {
    let status = match &error {
        RunError::NotNow(_) => StatusCode::CONFLICT,
        RunError::Report(_) | RunError::Workflow(_) => StatusCode::UNPROCESSABLE_ENTITY,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };

    Error::new(status, error.to_string())
}

pub(crate) fn no_run(name: &str) -> Error {
    Error::not_found(format!("flow has no run {name:?}"))
}

/// Refuses kinds of points that a read of the journal cannot take, as `journal::kinds_problem` finds them.
pub(crate) fn kinds_of_points(kinds: &[String]) -> Result<()> {
    match journal::kinds_problem(kinds) {
        Some(problem) => Err(Error::new(StatusCode::UNPROCESSABLE_ENTITY, problem)),
        None => Ok(()),
    }
}
