//! The app: its runs, its tools and the server's layers.

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use flow_api::{Api, ApiServices, Hooks, HooksServices, Page, PageServices, RUN};
use flow_core::channel::OrcaMail;
use flow_core::runner::Orca;
use flow_core::{Channel, Held, News, Runs};
use http::StatusCode;
use http::header::ORIGIN;
use quoll::server;
use quoll::tools::Tools;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::utils::no_run;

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
/// are served at [`TURNS`], as routes only. The routes of the page are served under `/api`: they change nothing.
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
    });
    let hooks = Hooks::router(HooksServices { turns: app }).layer(from_fn(no_browser));
    let tools = |groups: &[&str]| -> anyhow::Result<Tools> {
        let tools = Tools::new(Api::openapi(), api.clone()).only(groups)?;

        Ok(tools.allowed_origins(Vec::<&str>::new())?)
    };
    let agents = tools(&["Task"])?.from_request([RUN])?.mcp(AGENTS)?;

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

/// The layers. There is no time limit: an agent takes a while to start, and the calls of Orca and of git have their own.
pub fn server() -> server::Builder {
    server::builder()
        .with(server::request_id())
        .with(server::trace())
        .with(server::body_limit(1 << 20))
}
