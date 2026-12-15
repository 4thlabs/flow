//! What the program of an agent tells at the end of a turn.

use flow_api::{AfterTurn, EndedTurn, TurnsServer};
use flow_core::turns::Turn;
use quoll::{Response, Result};

use crate::App;
use crate::utils::{no_run, refused, to_its_end};

/// The most characters of the last words of an agent, or of an error, that the maintainer reads.
const LONGEST: usize = 1000;

impl TurnsServer for App {
    async fn ended(
        &self,
        name: &String,
        conversation: String,
        turn: EndedTurn,
    ) -> Result<Response<AfterTurn>> {
        let (app, name) = (self.clone(), name.clone());

        to_its_end(async move {
            let told = app.runs.turn_ended(&name, &conversation, read(turn)).await;
            let reason = told.ok_or_else(|| no_run(&name))?.map_err(refused)?;

            Ok(Response::new(AfterTurn {
                decision: reason.is_some().then(|| "block".to_owned()),
                reason,
            }))
        })
        .await
    }
}

fn read(turn: EndedTurn) -> Turn {
    if let Some(error) = turn.error {
        let details = turn.error_details.map(|details| format!(": {details}"));

        return Turn::Cut {
            why: shortened(error + &details.unwrap_or_default()),
        };
    }

    if !turn.background_tasks.is_empty() || !turn.session_crons.is_empty() {
        return Turn::Waits;
    }

    Turn::Over {
        words: shortened(turn.last_assistant_message.unwrap_or_default()),
    }
}

fn shortened(text: String) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}
