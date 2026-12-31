//! The app: its runs, its tools and the server's layers.

use std::net::IpAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use flow_api::{
    Api, ApiServices, CONVERSATION, Hooks, HooksServices, JournalPart, Page, PageServices, RUN,
};
use flow_core::channel::OrcaMail;
use flow_core::journal;
use flow_core::runner::Orca;
use flow_core::{Channel, Held, News, Runs};
use http::StatusCode;
use http::header::{HOST, ORIGIN};
use http::uri::Authority;
use quoll::server;
use quoll::tools::Tools;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::utils::{kinds_of_points, no_run, refused};

/// The path where an agent finds its tools.
pub const AGENTS: &str = "/agent/mcp";

/// The path where the program of an agent tells the end of its turns, before the name of its conversation.
pub const TURNS: &str = "/hooks/turns";

/// The path where the maintainer finds theirs.
pub const MAINTAINER: &str = "/mcp";

/// What the handlers share.
#[derive(Debug, Clone)]
pub struct App {
    /// The runs, whose agents are in Orca.
    pub runs: Arc<Runs<Orca>>,
    /// The session of the maintainer.
    pub mail: OrcaMail,
    /// The language of the maintainer.
    pub language: String,
}

impl App {
    /// The run `name`, for the caller alone until it drops it.
    pub(crate) async fn run(&self, name: &str) -> quoll::Result<Held<Orca>> {
        let run = self.runs.run(name).await;

        run.ok_or_else(|| no_run(name))
    }

    /// A part of the journal of the run `name`, as [`journal::part`] cuts it: of a run of the list, or with `cleaned`, of
    /// one put away in `cleaned/` too. Not with the lock of the run, which waits for the turn of its agent to end while it
    /// sends a prompt: an agent that reads its journal would wait for itself.
    pub(crate) async fn journal_part(
        &self,
        name: &str,
        cleaned: bool,
        from: Option<i64>,
        to: Option<i64>,
        points: &[String],
    ) -> quoll::Result<quoll::Response<JournalPart>> {
        kinds_of_points(points)?;

        let entries = match cleaned {
            true => self.runs.journal(name).await,
            false => self.runs.entries(name).await.map(Ok),
        };
        let entries = entries.ok_or_else(|| no_run(name))?.map_err(refused)?;

        Ok(quoll::Response::new(journal::part(
            entries, from, to, points,
        )))
    }
}

/// Brings each of `news` to the maintainer by `channel`, until flow stops. What does not reach them is told again when
/// they join, if it still waits.
pub async fn forward(mut news: UnboundedReceiver<News>, channel: impl Channel) {
    while let Some(last) = news.recv().await {
        if let Err(error) = channel.tell(&last).await {
            tracing::warn!("{} is {}, untold: {error}", last.run, last.status);
        }
    }
}

/// The tools, at [`AGENTS`] and [`MAINTAINER`]. An agent does not see those of the maintainer: it could answer its own
/// question. Their routes are not served, nor the tools to a page of a browser, as flow asks for no password. The hooks
/// are served at [`TURNS`], as routes only. The routes of the page are served under `/api`, to a `Host` of this machine
/// only: they change nothing.
///
/// # Errors
///
/// When the contract has no such group.
pub fn router(app: App) -> anyhow::Result<Router> {
    let api = Api::router(ApiServices {
        task: app.clone(),
        runs: app.clone(),
        workflows: app.clone(),
    });
    let page = Page::router(PageServices {
        workflows: app.clone(),
    })
    .layer(from_fn(this_machine));
    let hooks = Hooks::router(HooksServices { turns: app }).layer(from_fn(no_browser));
    let tools = |groups: &[&str]| -> anyhow::Result<Tools> {
        let tools = Tools::new(Api::openapi(), api.clone()).only(groups)?;

        Ok(tools.allowed_origins(Vec::<&str>::new())?)
    };
    let agents = tools(&["Task"])?
        .from_request([RUN, CONVERSATION])?
        .mcp(AGENTS)?;

    Ok(agents
        .merge(tools(&["Runs", "Workflows"])?.mcp(MAINTAINER)?)
        .merge(hooks)
        .merge(page))
}

/// Refuses a page of a browser, as the tools do: only a browser gives an `Origin`.
async fn no_browser(request: Request, next: Next) -> Response {
    match request.headers().contains_key(ORIGIN) {
        true => StatusCode::FORBIDDEN.into_response(),
        false => next.run(request).await,
    }
}

/// Refuses a request whose `Host` is not this machine: a page of a site whose name was made to lead to this machine
/// would be of the same origin as flow, and could read the answer.
async fn this_machine(request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(HOST)
        .and_then(|host| host.to_str().ok());

    match host.is_some_and(is_this_machine) {
        true => next.run(request).await,
        false => StatusCode::FORBIDDEN.into_response(),
    }
}

/// Whether `host`, the value of a header `Host`, names this machine: `localhost`, or an address of loopback.
fn is_this_machine(host: &str) -> bool {
    let Ok(authority) = host.parse::<Authority>() else {
        return false;
    };
    let name = authority.host();
    let address = name.trim_start_matches('[').trim_end_matches(']');

    name.eq_ignore_ascii_case("localhost")
        || address.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// The layers. There is no time limit: an agent takes a while to start, and the calls of Orca and of git have their own.
pub fn server() -> server::Builder {
    server::builder()
        .with(server::request_id())
        .with(server::trace())
        .with(server::body_limit(1 << 20))
}

#[cfg(test)]
mod tests {
    use super::is_this_machine;

    #[test]
    fn only_a_host_of_this_machine_is_taken() {
        for host in [
            "127.0.0.1:4170",
            "127.1.2.3",
            "localhost:5173",
            "LocalHost",
            "[::1]:4170",
        ] {
            assert!(is_this_machine(host), "{host}");
        }

        for host in [
            "evil.example:4170",
            "localhost.evil.example",
            "10.0.0.1:4170",
            "[::2]",
            "",
            "a b",
        ] {
            assert!(!is_this_machine(host), "{host}");
        }
    }
}
