//! The workflows, for the maintainer.

use flow_api::{WorkflowSummary, WorkflowsServer};
use quoll::{Response, Result};

use crate::App;
use crate::utils::refused;

impl WorkflowsServer for App {
    async fn list(&self) -> Result<Response<Vec<WorkflowSummary>>> {
        let workflows = self.runs.workflows().await.map_err(refused)?;

        Ok(Response::new(workflows))
    }
}
