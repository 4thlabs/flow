//! What the window and the page look like.

use flow_api::{LookServer, Theme};
use quoll::{Response, Result};

use crate::{App, User};

impl LookServer for App {
    async fn theme(&self, _: &User) -> Result<Response<Theme>> {
        Ok(Response::new(self.theme))
    }
}
