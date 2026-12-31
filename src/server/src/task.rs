//! What an agent does.

use flow_api::{JournalPart, Report, TaskServer};
use flow_core::journal;
use flow_core::runner::decode_conversation;
use flow_core::workflow::Given;
use quoll::{Response, Result};

use crate::App;
use crate::utils::{kinds_of_points, no_run, refused, to_its_end};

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

            let given = run.report(&conversation, report).await.map_err(refused)?;

            // The agent does not wait for what comes next. It may be stopped before it reads the answer, which loses
            // nothing: its report is kept.
            tokio::spawn(async move {
                if let Err(error) = run.advance().await {
                    tracing::error!("{name}: {error}");
                }
            });

            let answer = "flow has your report. Stop here: a message comes if there is more to do.";

            Ok(Response::new(answer.to_owned() + &said(&given)))
        })
        .await
    }

    async fn journal(
        &self,
        own: String,
        run: Option<String>,
        from: Option<i64>,
        to: Option<i64>,
        points: Vec<String>,
    ) -> Result<Response<JournalPart>> {
        kinds_of_points(&points)?;

        // The caller's own run is of the list: an agent has no run once it is cleaned. Not with the lock of the run,
        // which waits for the turn of this agent to end while it sends a prompt: the agent would wait for itself.
        let Some(name) = run else {
            let entries = self.runs.entries(&own).await.ok_or_else(|| no_run(&own))?;

            return Ok(Response::new(journal::part(entries, from, to, &points)));
        };

        if !self.runs.names().contains(&own) {
            return Err(no_run(&own));
        }

        // Another run is read as `runs_journal` reads it, with no lock either, a cleaned one too: a read changes
        // nothing.
        let journal = self.runs.journal(&name, &[]).await;
        let entries = journal.ok_or_else(|| no_run(&name))?.map_err(refused)?;

        Ok(Response::new(journal::part(entries, from, to, &points)))
    }
}

/// What the answer says of the ids that flow gave, after its sentence: nothing when it gave none.
fn said(given: &[Given]) -> String {
    if given.is_empty() {
        return String::new();
    }

    let ids: Vec<String> = given
        .iter()
        .map(|given| format!("{} (point {})", given.id, given.point + 1))
        .collect();

    format!(" flow gave the ids: {}.", ids.join(", "))
}
