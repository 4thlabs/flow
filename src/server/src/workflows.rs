//! The workflows, for the maintainer and the page.

use flow_api::{WorkflowDetail, WorkflowSummary, WorkflowsServer};
use quoll::{Error, Response, Result};

use crate::App;
use crate::utils::refused;

impl WorkflowsServer for App {
    async fn list(&self) -> Result<Response<Vec<WorkflowSummary>>> {
        let workflows = self.runs.workflows().await.map_err(refused)?;

        Ok(Response::new(workflows))
    }

    async fn show(&self, workflow: String) -> Result<Response<WorkflowDetail>> {
        let found = self.runs.workflow(&workflow).await.map_err(refused)?;
        let detail =
            found.ok_or_else(|| Error::not_found(format!("flow has no workflow {workflow:?}")))?;

        Ok(Response::new(detail))
    }
}
