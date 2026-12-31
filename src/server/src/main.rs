//! The program flow. `flow serve <settings.toml>` serves the runs, `flow test <folder>` tests the workflow of a
//! folder: its cases, then its random runs, and `flow token` makes the token of the routes of the runs.

use std::ffi::OsStr;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, bail};
use flow_core::Runs;
use flow_core::channel::OrcaMail;
use flow_core::runner::Orca;
use flow_server::{App, Settings};
use flow_test::Seeds;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    match args.as_slice() {
        [command, file] if command.as_os_str() == "serve" => serve(file).await,
        [command] if command.as_os_str() == "token" => token(),
        [command, folder, options @ ..] if command.as_os_str() == "test" => {
            let seeds = seeds(options)?;
            let folder = folder.clone();

            tokio::task::spawn_blocking(move || flow_server::test(&folder, seeds)).await??;
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}

/// How the program is called.
const USAGE: &str = "usage: flow serve <settings.toml>
       flow test <folder> [--runs N] [--seed S]
       flow token";

/// Makes the token of the routes of the runs, and prints it with the line of the settings that holds its hash. It writes
/// no file: flow keeps the token nowhere.
fn token() -> anyhow::Result<()> {
    let (token, hash) = flow_server::token()?;

    println!("The token, which flow keeps nowhere: give it to your session and to the UI.");
    println!("  {token}");
    println!("The line of the settings, at their root:");
    println!("  token_hash = \"{hash}\"");
    Ok(())
}

/// The seeds of `flow test`, from its options: `--runs N`, `--seed S`, or neither.
fn seeds(options: &[PathBuf]) -> anyhow::Result<Seeds> {
    let number = |text: &OsStr| match text.to_str().map(str::parse) {
        Some(Ok(number)) => Ok(number),
        _ => Err(anyhow::anyhow!(
            "{} is not a number\n{USAGE}",
            text.display()
        )),
    };

    match options {
        [] => Ok(Seeds::Default),
        [option, runs] if option.as_os_str() == "--runs" => {
            Ok(Seeds::Runs(number(runs.as_os_str())?))
        }
        [option, seed] if option.as_os_str() == "--seed" => {
            Ok(Seeds::One(number(seed.as_os_str())?))
        }
        _ => bail!("{USAGE}"),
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
    let listener = bind("listen", settings.listen).await?;
    let url = format!("http://{}", listener.local_addr()?);
    // Only when the settings ask: other machines may reach it.
    let remote = match &settings.ui {
        Some(ui) => Some((bind("ui.listen", ui.listen).await?, ui.hosts.clone())),
        None => None,
    };
    let mail = OrcaMail::new(&settings.orca, settings.runs.join("maintainer"));
    let orca = Orca::new(
        settings.orca,
        format!("{url}{}", flow_server::AGENTS),
        format!("{url}{}", flow_server::TURNS),
    );
    let (tell, news) = mpsc::unbounded_channel();
    let (runs, failures) = Runs::open(
        orca,
        &settings.workflows,
        &settings.runs,
        tell,
        settings.parallel,
    )
    .await?;
    let runs = Arc::new(runs);
    let app = App {
        runs: Arc::clone(&runs),
        mail: mail.clone(),
        language: settings.language,
        token: settings.token_hash,
    };
    let router = flow_server::router(app.clone())?;

    for (name, error) in failures {
        tracing::error!("{name} is left out: {error}");
    }

    tokio::spawn(flow_server::forward(news, mail));

    let queue = Arc::clone(&runs);

    tokio::spawn(async move { queue.serve().await });

    let page = settings.page;
    let server = || match &page {
        Some(page) => flow_server::server().page(page),
        None => flow_server::server(),
    };

    if let Some((listener, _)) = &remote {
        tracing::info!(
            "the UI of flow is also at http://{}/api",
            listener.local_addr()?
        );
    }

    let ui = async {
        let Some((listener, hosts)) = remote else {
            return Ok(());
        };

        server()
            .serve_on(listener, flow_server::remote(app, hosts))
            .await
    };

    if page.is_some() {
        tracing::info!("the page of flow is at {url}");
    }

    tracing::info!("the tools of flow are at {url}{}", flow_server::MAINTAINER);
    tokio::try_join!(server().serve_on(listener, router), ui)?;
    runs.close().await;
    Ok(())
}

/// Listens on `address`, which the key `key` of the settings gives, and names both when it cannot, such as when another
/// program, or the other address of flow, has it.
async fn bind(key: &str, address: SocketAddr) -> anyhow::Result<TcpListener> {
    let listener = TcpListener::bind(address).await;

    listener.with_context(|| format!("flow cannot listen on `{key}`, {address}"))
}
