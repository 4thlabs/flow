//! What the program of an agent tells at the end of a turn.

use flow_api::TurnsServer;
use quoll::{Error, Response, Result};
use serde_json::Value;

use crate::App;
use crate::utils::{no_run, refused, to_its_end};

impl TurnsServer for App {
    async fn ended(
        &self,
        name: String,
        conversation: String,
        told: Value,
    ) -> Result<Response<Value>> {
        let app = self.clone();

        to_its_end(async move {
            let harness = app.runs.harness();
            let turn = harness
                .turn(told)
                .map_err(|error| Error::bad_request(error.to_string()))?;
            let words = app.runs.turn_ended(&name, &conversation, turn).await;
            let words = words.ok_or_else(|| no_run(&name))?.map_err(refused)?;

            Ok(Response::new(harness.answer(words)))
        })
        .await
    }
}
