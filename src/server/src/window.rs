//! `flow window`: the window of the UI, on a flow in its process, or on a flow that runs elsewhere.

use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail};
use flow_api::{Api, ApiClient};
use quoll::client;
use tokio::runtime::Runtime;
use tokio::sync::watch;

use crate::{Flow, Settings, Window};

/// What `flow window` says, in a flow built without its window.
pub(crate) const NO_WINDOW: &str = "this flow was built without its window: build it with `cargo build -p flow-server --features window`";

/// The variable of the environment that holds the token of the flow of `--server`, when no `--token-file` is given.
pub(crate) const FLOW_TOKEN: &str = "FLOW_TOKEN";

/// The title of the window, the `name` of `src/ui/nsh.json`, as `nsh run` names the window.
#[cfg(any(feature = "window", test))]
const TITLE: &str = "flow";

/// The id of the app, the `id` of `src/ui/nsh.json`, which each system gives the window.
#[cfg(any(feature = "window", test))]
const APP_ID: &str = "io.github.fourthlabs.flow";

/// Opens the window on a client, until it is closed: `None` in a flow built without the feature `window`.
#[cfg(feature = "window")]
const OPEN: Option<fn(ApiClient) -> anyhow::Result<ExitCode>> = Some(open);
#[cfg(not(feature = "window"))]
const OPEN: Option<fn(ApiClient) -> anyhow::Result<ExitCode>> = None;

#[cfg(all(feature = "window", target_os = "linux"))]
use nsh_platform_linux as platform;
#[cfg(all(feature = "window", target_os = "macos"))]
use nsh_platform_macos as platform;
#[cfg(all(feature = "window", target_os = "windows"))]
use nsh_platform_windows as platform;

/// Opens the window of the UI, until it is closed: on the flow that `--server` names, with its token, or on the runs of
/// the settings, which a flow in the process serves, to the window and to the agents, as `flow serve` does.
///
/// # Errors
///
/// When flow is built without the feature `window`, before anything starts. On a server: when it has no token, or its
/// URL is no URL. On the settings: when they are wrong, another flow has their runs, or flow cannot serve them.
pub fn window(args: Window) -> anyhow::Result<ExitCode> {
    let Some(open) = OPEN else {
        bail!(NO_WINDOW);
    };

    match (args.server, args.settings) {
        (Some(url), _) => {
            let token = remote_token(args.token_file.as_deref(), std::env::var(FLOW_TOKEN).ok())?;
            let api = client::builder()
                .with(client::bearer(token))
                .build::<Api>(&url)?;

            open(api)
        }
        (None, Some(settings)) => local(&settings, open),
        (None, None) => bail!("`flow window` takes settings, or a flow with `--server`"),
    }
}

/// The window on a flow in the process, which holds the runs of `settings` until the window is closed: then it stops,
/// as on Ctrl-C, and closes them. The agents go on without it.
fn local(
    settings: &Path,
    open: fn(ApiClient) -> anyhow::Result<ExitCode>,
) -> anyhow::Result<ExitCode> {
    let runtime = Runtime::new()?;
    let flow = runtime.block_on(async { Flow::open(Settings::read(settings)?).await })?;
    let api = flow.local(runtime.handle().clone())?;
    let (stop, stopped) = watch::channel(false);
    let closed = stopped.clone();
    let served = runtime.spawn(async move {
        let served = flow.serve(Some(stopped)).await;

        // Ctrl-C or SIGTERM stopped flow, which has closed its runs, while the window is open: the window goes with
        // it, as a program does on Ctrl-C.
        if !*closed.borrow() {
            if let Err(error) = &served {
                tracing::error!("{error:#}");
            }

            std::process::exit(i32::from(served.is_err()));
        }

        served
    });
    let shown = open(api);

    stop.send_replace(true);
    runtime.block_on(served)??;
    shown
}

/// The token of a flow that runs elsewhere: from the file `file`, trimmed, when it is given, as it is named on the
/// command, else from `env`, the value of [`FLOW_TOKEN`]. Never from the command line, which the other users of the
/// machine can read.
fn remote_token(file: Option<&Path>, env: Option<String>) -> anyhow::Result<String> {
    let token = match file {
        Some(file) => Some(std::fs::read_to_string(file).with_context(|| {
            format!(
                "flow cannot read the token of `--token-file`, {}",
                file.display()
            )
        })?),
        None => env,
    };

    match token.as_deref().map(str::trim) {
        Some(token) if !token.is_empty() => Ok(token.to_owned()),
        _ => bail!(
            "`flow window --server` takes the token of that flow: from the file of `--token-file`, or from the \
             variable `{FLOW_TOKEN}`"
        ),
    }
}

/// Gives the UI `api`, then opens its window on the main thread, until it is closed.
#[cfg(feature = "window")]
fn open(api: ApiClient) -> anyhow::Result<ExitCode> {
    use std::process::Termination;

    flow_ui::launched_with(api).map_err(anyhow::Error::msg)?;

    Ok(platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<flow_ui::App>()),
        platform::AppOptions {
            title: TITLE.to_owned(),
            app_id: APP_ID.to_owned(),
            size: (1440, 1080),
            ..Default::default()
        },
    )
    .report())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn the_window_is_named_as_in_nsh_json() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/nsh.json");
        let manifest = std::fs::read_to_string(&path).expect("the UI has its nsh.json");

        assert!(
            manifest.contains(&format!("\"name\": \"{TITLE}\"")),
            "{manifest}"
        );
        assert!(
            manifest.contains(&format!("\"id\": \"{APP_ID}\"")),
            "{manifest}"
        );
    }

    #[test]
    fn the_token_of_a_server_comes_from_its_file_first_then_from_the_environment() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("token");

        std::fs::write(&file, "from-the-file\n").expect("it writes");

        assert_eq!(
            remote_token(Some(&file), Some("from-the-environment".to_owned())).ok(),
            Some("from-the-file".to_owned())
        );
        assert_eq!(
            remote_token(None, Some(" from-the-environment\n".to_owned())).ok(),
            Some("from-the-environment".to_owned())
        );

        for env in [None, Some(String::new()), Some(" \n".to_owned())] {
            let error = remote_token(None, env.clone())
                .expect_err("no token")
                .to_string();

            assert!(
                error.contains("--token-file") && error.contains(FLOW_TOKEN),
                "{env:?}: {error}"
            );
        }

        let missing = remote_token(Some(&folder.path().join("none")), None).expect_err("no file");

        assert!(missing.to_string().contains("--token-file"), "{missing}");

        std::fs::write(&file, "\n").expect("it writes");
        assert!(remote_token(Some(&file), Some("x".to_owned())).is_err());
    }
}
