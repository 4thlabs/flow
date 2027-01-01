//! The program flow, on its settings: its runs, alone on their folder, which it serves with their tools and the routes
//! of the UI, and to the window of its process.

use std::fs::{File, TryLockError};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, bail};
use axum::Router;
use flow_api::{Api, ApiClient};
use flow_core::Runs;
use flow_core::channel::OrcaMail;
use flow_core::runner::{Orca, Pair, Process, Side};
use quoll::client;
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, watch};

use crate::{App, RunnerKind, Runners, Settings};

/// The file of the folder of the runs that the flow which has them holds locked.
const LOCK: &str = "flow.lock";

/// How long flow still serves, once it is told to stop, while its runs close: an agent that starts then needs its tools.
/// It is longer than a start of an agent takes.
const CLOSE: Duration = Duration::from_secs(120);

/// flow, with its runs open and the addresses that it listens on, until it serves them.
#[derive(Debug)]
pub struct Flow {
    /// What the routes are served on, which the window of the process is given too.
    app: App,
    runs: Arc<Runs<Runners>>,
    /// The process runner, whose agents end with flow.
    process: Process,
    url: String,
    listener: TcpListener,
    router: Router,
    /// The second address, and what it serves.
    remote: Option<(TcpListener, Router)>,
    page: Option<PathBuf>,
    /// Keeps any other flow off the runs, until they are closed: two would start the same agents.
    lock: File,
}

impl Flow {
    /// Takes the runs of `settings`, alone: first the lock of their folder, which is created when it is not there, then
    /// the addresses, so that a second flow on the same runs says so, rather than that it cannot listen. Then the process
    /// runner stops what an earlier flow left of its agents, whatever the runner of new runs is: no agent runs twice.
    /// Then it opens the runs, each with the runner that started it, and each one goes on alone: the queue starts them,
    /// and their news go to the user.
    ///
    /// # Errors
    ///
    /// When another flow has the runs, an address cannot be listened on, what an earlier flow left cannot be stopped, or
    /// the runs cannot be opened.
    pub async fn open(settings: Settings) -> anyhow::Result<Self> {
        let folder = settings.runs.clone();
        let lock = tokio::task::spawn_blocking(move || lock(&folder)).await??;
        let listener = bind("listen", settings.listen).await?;
        let url = format!("http://{}", listener.local_addr()?);
        // Only when the settings ask: other machines may reach it.
        let remote = match &settings.ui {
            Some(ui) => Some((bind("ui.listen", ui.listen).await?, ui.hosts.clone())),
            None => None,
        };
        let mail = OrcaMail::new(&settings.orca, settings.runs.join("maintainer"));
        let (tools, turns) = (
            format!("{url}{}", crate::AGENTS),
            format!("{url}{}", crate::TURNS),
        );
        let orca = Orca::new(settings.orca, tools.clone(), turns.clone());
        let process = settings.runs.join(RunnerKind::Process.name());
        let process = Process::new(
            process,
            tools,
            turns,
            settings.runner.worktrees,
            settings.runner.repos,
        )
        .await
        .context("the process runner cannot start")?;
        let new = match settings.runner.kind {
            RunnerKind::Orca => Side::First,
            RunnerKind::Process => Side::Second,
        };
        let runner = Pair::new(
            (RunnerKind::Orca.name().to_owned(), orca),
            (RunnerKind::Process.name().to_owned(), process.clone()),
            new,
        );
        let (tell, news) = mpsc::unbounded_channel();
        let (runs, failures) = Runs::open(
            runner,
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
            theme: settings.theme,
        };
        let router = crate::router(app.clone(), settings.origins)?;
        let remote = remote.map(|(listener, hosts)| (listener, crate::remote(app.clone(), hosts)));

        for (name, error) in failures {
            tracing::error!("{name} is left out: {error}");
        }

        tokio::spawn(crate::forward(news, mail));

        let queue = Arc::clone(&runs);

        tokio::spawn(async move { queue.serve().await });
        Ok(Self {
            app,
            runs,
            process,
            url,
            listener,
            router,
            remote,
            page: settings.page,
            lock,
        })
    }

    /// The client of the routes of the UI, served in the process on `runtime`, with no port: the window of the process
    /// calls it. Its token is made here, and lives as long as the process: the settings hold the hash of another one,
    /// which the window never has. The client keeps the server, which ends with the last of its clones.
    ///
    /// # Errors
    ///
    /// When the system gives no randomness for the token, or the client cannot be made.
    pub fn local(&self, runtime: Handle) -> anyhow::Result<ApiClient> {
        let (token, hash) = crate::token()?;
        let api = crate::api(App {
            token: Some(hash),
            ..self.app.clone()
        });
        let served = crate::server().in_process_on(runtime, api);

        Ok(client::builder()
            .with(client::bearer(token))
            .build::<Api>(&served)?)
    }

    /// Serves the runs until flow is told to stop, then closes them, and only then lets another flow have them. It still
    /// serves while they close, for up to [`CLOSE`]: an agent that starts then reaches its tools, and its start is not
    /// lost. The agents of Orca go on without it, and it finds them again at its next start. Those of the process
    /// runner end with it, and it takes each one on again at its next start, with a message that says that its turn
    /// was cut. Ctrl-C and `SIGTERM` stop it, and so does `stop` when it is given, once it is `true` or its sender is
    /// dropped, as when the window of the process closes.
    ///
    /// # Errors
    ///
    /// When the signals cannot be waited for, or an address can no longer be served.
    pub async fn serve(self, stop: Option<watch::Receiver<bool>>) -> anyhow::Result<()> {
        let Self {
            app: _,
            runs,
            process,
            url,
            listener,
            router,
            remote,
            page,
            lock,
        } = self;
        // Kept to the end: with no `stop`, the signals alone stop flow.
        let (_no_stop, never) = watch::channel(false);
        // quoll waits on its own stop in the place of the signals: they are waited for here, from now on.
        let mut stop = or_signalled(stop.unwrap_or(never))?;
        // The servers stop once the runs are closed, not when flow is told to stop.
        let (down, is_down) = watch::channel(false);
        let server = || {
            let server = match &page {
                Some(page) => crate::server().page(page),
                None => crate::server(),
            };
            let mut is_down = is_down.clone();

            server.shutdown(async move {
                let _ = is_down.wait_for(|down| *down).await;
            })
        };

        if let Some((listener, _)) = &remote {
            tracing::info!(
                "the UI of flow is also at http://{}/api",
                listener.local_addr()?
            );
        }

        let ui = async {
            let Some((listener, router)) = remote else {
                return Ok(());
            };

            server().serve_on(listener, router).await
        };

        if page.is_some() {
            tracing::info!("the page of flow is at {url}");
        }

        tracing::info!("the tools of flow are at {url}{}", crate::MAINTAINER);

        let mut servers = pin!(async { tokio::try_join!(server().serve_on(listener, router), ui) });
        let mut closing = pin!(runs.close());
        // Until flow is told to stop, or an address fails.
        let failed = tokio::select! {
            served = &mut servers => Some(served),
            // A sender dropped stops it too: an error of the wait is a stop.
            _ = stop.wait_for(|stop| *stop) => None,
        };
        let is_closed = match failed {
            Some(_) => false,
            None => tokio::time::timeout(CLOSE, &mut closing).await.is_ok(),
        };

        if !is_closed && failed.is_none() {
            tracing::warn!("the runs did not close in {CLOSE:?}: flow no longer serves them");
        }

        down.send_replace(true);

        let served = match failed {
            Some(served) => served,
            None => servers.await,
        };

        // Closed even when an address failed, and only then given to another flow. No run goes on once its agents are
        // stopped.
        if !is_closed {
            closing.await;
        }

        process.close().await;
        drop(lock);
        served?;
        Ok(())
    }
}

/// What stops flow: `stop`, or Ctrl-C or `SIGTERM`, whichever comes first. The signals are taken at once, before the
/// servers start: one that comes while they start is not lost.
fn or_signalled(mut stop: watch::Receiver<bool>) -> anyhow::Result<watch::Receiver<bool>> {
    let signalled = signalled().context("flow cannot wait for Ctrl-C and SIGTERM")?;
    let (tell, told) = watch::channel(false);

    tokio::spawn(async move {
        tokio::select! {
            // A sender dropped stops it too: an error of the wait is a stop.
            _ = stop.wait_for(|stop| *stop) => {}
            () = signalled => tracing::info!("flow stops, as it was told to by a signal"),
        }

        tell.send_replace(true);
    });

    Ok(told)
}

/// Ctrl-C and `SIGTERM`, the first of them, as quoll stops a server on.
#[cfg(unix)]
fn signalled() -> std::io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;

    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
    })
}

/// Ctrl-C, as quoll stops a server on.
#[cfg(not(unix))]
fn signalled() -> std::io::Result<impl Future<Output = ()>> {
    let mut ctrl_c = tokio::signal::windows::ctrl_c()?;

    Ok(async move {
        ctrl_c.recv().await;
    })
}

/// Locks the file [`LOCK`] of `folder`, which is created when it is not there, for one flow at a time: it is a file, and
/// `Runs::open` takes only the folders that hold a run.
fn lock(folder: &Path) -> anyhow::Result<File> {
    std::fs::create_dir_all(folder).with_context(|| {
        format!(
            "flow cannot make the folder of the runs, {}",
            folder.display()
        )
    })?;

    let file = folder.join(LOCK);
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&file)
        .with_context(|| format!("flow cannot open {}", file.display()))?;

    match lock.try_lock() {
        Ok(()) => Ok(lock),
        Err(TryLockError::WouldBlock) => bail!(
            "another flow has the runs of {}: stop it first",
            folder.display()
        ),
        Err(TryLockError::Error(error)) => {
            Err(error).with_context(|| format!("flow cannot lock {}", file.display()))
        }
    }
}

/// Listens on `address`, which the key `key` of the settings gives, and names both when it cannot, such as when another
/// program, or the other address of flow, has it.
async fn bind(key: &str, address: SocketAddr) -> anyhow::Result<TcpListener> {
    let listener = TcpListener::bind(address).await;

    listener.with_context(|| format!("flow cannot listen on `{key}`, {address}"))
}
