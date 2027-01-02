//! The terminals of the user.

use flow_api::{
    NewTerminal, Terminal, TerminalBytes, TerminalEvent, TerminalSize, TerminalsServer,
};
use flow_core::TerminalsError;
use flow_core::terminal::{Output, Piece, TerminalError};
use futures_util::stream;
use http::StatusCode;
use quoll::{Bytes, Error, Events, Response, Result};

use crate::utils::to_its_end;
use crate::{App, User};

impl TerminalsServer for App {
    async fn list(&self, _: &User) -> Result<Response<Vec<Terminal>>> {
        Ok(Response::new(self.terminals.views()))
    }

    async fn open(&self, _: &User, new: NewTerminal) -> Result<Response<Terminal>> {
        let opened = self.terminals.open(new, &self.runs).await;

        Ok(Response::new(opened.map_err(not_opened)?))
    }

    async fn follow(
        &self,
        _: &User,
        id: String,
        from: Option<u64>,
    ) -> Result<Response<Events<TerminalEvent>>> {
        let terminal = self.terminals.get(&id).ok_or_else(|| no_terminal(&id))?;
        let output = terminal.follow(from.unwrap_or(0)).map_err(refused)?;

        Ok(Response::new(Events::new(stream::unfold(
            Some(output),
            async |output| event(output?).await,
        ))))
    }

    async fn write(&self, _: &User, id: String, bytes: Bytes) -> Result<Response<()>> {
        let terminal = self.terminals.get(&id).ok_or_else(|| no_terminal(&id))?;

        terminal.write(bytes.into_vec()).await.map_err(refused)?;
        Ok(Response::new(()))
    }

    async fn resize(&self, _: &User, id: String, size: TerminalSize) -> Result<Response<()>> {
        let resized = self.terminals.resize(&id, size);

        Ok(Response::new(resized.ok_or_else(|| no_terminal(&id))?))
    }

    async fn close(&self, _: &User, id: String) -> Result<Response<()>> {
        let app = self.clone();

        // Else it would stay in the list when its client hangs up.
        to_its_end(async move {
            let closed = app.terminals.close(&id).await;

            Ok(Response::new(closed.ok_or_else(|| no_terminal(&id))?))
        })
        .await
    }
}

/// The next event of `output`, and what comes after it: nothing once the program has ended.
async fn event(mut output: Output) -> Option<(TerminalEvent, Option<Output>)> {
    let event = match output.next().await {
        Some(Piece::Printed(printed)) => TerminalEvent::Output {
            place: printed.place,
            bytes: TerminalBytes(printed.bytes),
        },
        Some(Piece::Skipped(skipped)) => TerminalEvent::Skipped {
            place: skipped.place,
            restore: TerminalBytes(skipped.restore),
        },
        None => return Some((TerminalEvent::End { end: output.end()? }, None)),
    };

    Some((event, Some(output)))
}

fn no_terminal(id: &str) -> Error {
    Error::not_found(format!("flow has no terminal {id:?}"))
}

/// The answer to a terminal that is not opened.
fn not_opened(error: TerminalsError) -> Error {
    let status = match error {
        TerminalsError::NoRun(_) => StatusCode::NOT_FOUND,
        TerminalsError::NoWorktree(_) | TerminalsError::Gone(_) => StatusCode::CONFLICT,
        TerminalsError::NoFolder(_) => StatusCode::UNPROCESSABLE_ENTITY,
        TerminalsError::Stops => StatusCode::SERVICE_UNAVAILABLE,
        TerminalsError::Terminal(error) => return refused(error),
    };

    Error::new(status, error.to_string())
}

/// The answer to what a terminal did not do.
fn refused(error: TerminalError) -> Error {
    let status = match error {
        TerminalError::Start(..) => StatusCode::INTERNAL_SERVER_ERROR,
        TerminalError::Unread => StatusCode::CONFLICT,
        TerminalError::Place { .. } => StatusCode::UNPROCESSABLE_ENTITY,
    };

    Error::new(status, error.to_string())
}
