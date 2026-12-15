//! Who calls: an agent says the name of its run, as its token. It is no password, as flow serves this machine only.

use quoll::{Authenticate, Bearer, Error, Result};

use crate::App;

impl Authenticate<Bearer> for App {
    /// The name of the run of the agent.
    type Caller = String;

    async fn authenticate(&self, token: String) -> Result<String> {
        match self.runs.names().contains(&token) {
            true => Ok(token),
            false => Err(Error::unauthorized("flow has no such run")),
        }
    }
}
