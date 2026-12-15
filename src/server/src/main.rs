//! The program flow. `flow serve <settings.toml>` serves the runs.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::bail;
use flow_core::Runs;
use flow_core::runner::Orca;
use flow_server::{App, Settings};
use tokio::net::TcpListener;
use tokio::time::{MissedTickBehavior, interval};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// The time between two looks at the agents.
const WATCH: Duration = Duration::from_secs(15);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    match args.as_slice() {
        [command, file] if command.as_os_str() == "serve" => serve(file).await,
        _ => bail!("usage: flow serve <settings.toml>"),
    }
}

/// Serves the runs until flow is told to stop. The agents go on without it, and it finds them again at its next start.
async fn serve(file: &Path) -> anyhow::Result<()> {
    let log = fmt::layer().with_writer(|| quoll::log::Scrubbed::new(std::io::stderr()));
    // rmcp writes three lines for each call.
    let levels = Targets::new()
        .with_default(LevelFilter::INFO)
        .with_target("rmcp", LevelFilter::WARN);

    tracing_subscriber::registry().with(log).with(levels).init();

    let settings = Settings::read(file)?;
    let listener = TcpListener::bind(settings.listen).await?;
    let url = format!("http://{}", listener.local_addr()?);
    let orca = Orca::new(settings.orca, format!("{url}{}", flow_server::AGENTS));
    let (runs, failures) = Runs::open(orca, &settings.workflows, &settings.runs).await?;
    let runs = Arc::new(runs);
    let router = flow_server::router(App {
        runs: Arc::clone(&runs),
        language: settings.language,
    })?;

    for (name, error) in failures {
        tracing::error!("{name} is left out: {error}");
    }

    tokio::spawn(watch(Arc::clone(&runs)));
    tracing::info!("the tools of flow are at {url}{}", flow_server::MAINTAINER);
    flow_server::server().serve_on(listener, router).await?;
    runs.close().await;
    Ok(())
}

/// Looks at the agents for ever.
async fn watch(runs: Arc<Runs<Orca>>) {
    let mut time = interval(WATCH);

    time.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        time.tick().await;

        for (name, error) in runs.watch().await {
            tracing::error!("{name}: {error}");
        }
    }
}
