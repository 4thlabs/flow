//! The workflows, for the maintainer and the page.

use flow_api::{WorkflowDetail, WorkflowSummary, WorkflowsServer};
use quoll::{Error, Response, Result};

use crate::utils::refused;
use crate::{App, User};

impl WorkflowsServer for App {
    async fn list(&self, _: Option<&User>) -> Result<Response<Vec<WorkflowSummary>>> {
        let workflows = self.runs.workflows().await.map_err(refused)?;

        Ok(Response::new(workflows))
    }

    async fn show(&self, _: Option<&User>, workflow: String) -> Result<Response<WorkflowDetail>> {
        let found = self.runs.workflow(&workflow).await.map_err(refused)?;
        let detail =
            found.ok_or_else(|| Error::not_found(format!("flow has no workflow {workflow:?}")))?;

        Ok(Response::new(detail))
    }
}
