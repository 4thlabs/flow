//! The app: its runs, its tools and the server's layers.

use std::sync::Arc;

use axum::Router;
use flow_api::{Api, ApiServices};
use flow_core::channel::OrcaMail;
use flow_core::runner::Orca;
use flow_core::{Channel, Held, News, Runs};
use quoll::tools::Tools;
use quoll::{Error, server};
use tokio::sync::mpsc::UnboundedReceiver;

/// The path where an agent finds its tools.
pub const AGENTS: &str = "/agent/mcp";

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

        run.ok_or_else(|| Error::not_found(format!("flow has no run {name:?}")))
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
/// question. The routes themselves are not served, nor the tools to a page of a browser, as flow asks for no password.
///
/// # Errors
///
/// When the contract has no such group.
pub fn router(app: App) -> anyhow::Result<Router> {
    let api = Api::router(ApiServices {
        task: app.clone(),
        runs: app,
    });
    let tools = |group| -> anyhow::Result<Tools> {
        let tools = Tools::new(Api::openapi(), api.clone()).only([group])?;

        Ok(tools.allowed_origins(Vec::<&str>::new())?)
    };
    let agents = tools("Task")?.mcp(AGENTS)?;

    Ok(agents.merge(tools("Runs")?.mcp(MAINTAINER)?))
}

/// The layers. There is no time limit: an agent takes a while to start, and the calls of Orca and of git have their own.
pub fn server() -> server::Builder {
    server::builder()
        .with(server::request_id())
        .with(server::trace())
        .with(server::body_limit(1 << 20))
}
