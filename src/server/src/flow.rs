//! The program flow, on its settings: it serves the runs, their tools and the routes of the UI.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use flow_core::Runs;
use flow_core::channel::OrcaMail;
use flow_core::runner::Orca;
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use crate::{App, Settings};

/// Serves the runs until flow is told to stop. The agents go on without it, and it finds them again at its next start.
///
/// # Errors
///
/// When the settings are wrong, an address cannot be listened on, or the runs cannot be opened.
pub async fn serve(file: &Path) -> anyhow::Result<()> {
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
        format!("{url}{}", crate::AGENTS),
        format!("{url}{}", crate::TURNS),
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
    let router = crate::router(app.clone())?;

    for (name, error) in failures {
        tracing::error!("{name} is left out: {error}");
    }

    tokio::spawn(crate::forward(news, mail));

    let queue = Arc::clone(&runs);

    tokio::spawn(async move { queue.serve().await });

    let page = settings.page;
    let server = || match &page {
        Some(page) => crate::server().page(page),
        None => crate::server(),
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

        server().serve_on(listener, crate::remote(app, hosts)).await
    };

    if page.is_some() {
        tracing::info!("the page of flow is at {url}");
    }

    tracing::info!("the tools of flow are at {url}{}", crate::MAINTAINER);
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
