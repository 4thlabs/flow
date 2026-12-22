//! What an agent does.

use flow_api::{Report, TaskServer};
use flow_core::runner::decode_conversation;
use quoll::{Response, Result};

use crate::App;
use crate::utils::{refused, to_its_end};

impl TaskServer for App {
    async fn report(
        &self,
        name: String,
        conversation: String,
        report: Report,
    ) -> Result<Response<String>> {
        let app = self.clone();

        to_its_end(async move {
            let mut run = app.run(&name).await?;

            // A value that no name gives is refused as any conversation that has not the run: none has an empty name.
            let conversation = decode_conversation(&conversation).unwrap_or_default();

            run.report(&conversation, report).await.map_err(refused)?;

            // The agent does not wait for what comes next. It may be stopped before it reads the answer, which loses
            // nothing: its report is kept.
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
