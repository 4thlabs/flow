//! What an agent does.

use flow_api::{Report, TaskServer};
use quoll::{Response, Result};

use crate::App;
use crate::utils::{refused, to_its_end};

impl TaskServer for App {
    async fn report(&self, name: &String, report: Report) -> Result<Response<String>> {
        let (app, name) = (self.clone(), name.clone());

        to_its_end(async move {
            let mut run = app.run(&name).await?;

            run.report(report).await.map_err(refused)?;

            // After the answer, as the run may stop the agent that waits for it.
            tokio::spawn(async move {
                if let Err(error) = run.advance().await {
                    tracing::error!("{name}: {error}");
                }
            });

            let answer = "flow has your report. Stop here: a message comes if there is more to do.";

            Ok(Response::new(answer.to_owned()))
        })
        .await
    }
}
