//! What feeds the store from flow: the client, once flow answers it, then the runs, their places and their changes, from
//! the stream of the runs, and the workflows that the runs follow.

use std::pin::pin;
use std::time::Duration;

use flow_api::{ApiClient, Change, Look as _, Run, Runs as _, Theme, Workflows as _};
use futures_util::StreamExt;
use nsh_core::prelude::*;
use quoll::client::{self, Followed};

use crate::components::refused;
use crate::store::{self, Feed};
use crate::{address, runs, token};

/// The wait before flow is called again, when it did not answer.
const AGAIN: Duration = Duration::from_secs(1);

/// The client of flow, which sends `token`, and the theme of flow, once flow has answered it. Until then, the store says
/// why it did not, and flow is called again after a wait.
///
/// # Errors
///
/// When flow refuses the token, which the UI then forgets: no call would take it.
pub(crate) async fn connect(token: String) -> Result<(ApiClient, Theme), String> {
    store::set_feed(Feed::Connecting);

    loop {
        let read = match address::client(&token).await {
            Ok(api) => api.look().theme().await.map(|theme| (api, theme)),
            Err(why) => {
                store::set_feed(Feed::Lost(why));
                timer(AGAIN).await;
                continue;
            }
        };

        match read {
            Ok(connected) => return Ok(connected),
            Err(error) if is_refused(&error) => {
                let why = said(&error);

                token::refused(&why);
                return Err(why);
            }
            Err(error) => store::set_feed(Feed::Lost(said(&error))),
        }

        timer(AGAIN).await;
    }
}

/// Follows the runs into the store, from the stream of their changes, for as long as the view that calls it is there:
/// its task ends with it, and the stream it reads with it.
pub(crate) fn follow(api: ApiClient) {
    spawn(async move {
        loop {
            let events = api.clone();
            let mut changes = pin!(client::follow(async move || events.runs().events().await));

            while let Some(followed) = changes.next().await {
                match followed {
                    // flow watches the runs for this stream once its call has answered: the runs read after it miss no
                    // change. So does a change that does not read, from a newer flow: the runs say what it did.
                    Followed::Connected | Followed::Skipped(_) => read_all(&api).await,
                    Followed::Item(Change::Run { name }) => read_run(&api, name).await,
                    Followed::Item(Change::Parallel) => read_parallel(&api).await,
                    Followed::Reconnecting { error, .. } => store::set_feed(match error {
                        Some(error) => Feed::Lost(said(&error)),
                        None => Feed::Connecting,
                    }),
                    Followed::Stopped(error) if is_refused(&error) => {
                        return token::refused(&said(&error));
                    }
                    // The last state of this stream: it is called again after a wait.
                    Followed::Stopped(error) => store::set_feed(Feed::Lost(said(&error))),
                }
            }

            timer(AGAIN).await;
        }
    });
}

/// Reads the places and the runs until they are read: the UI is live only then. Then it reads again each workflow that
/// the runs follow, as their files may have changed meanwhile. The stream waits meanwhile, and keeps its changes.
async fn read_all(api: &ApiClient) {
    loop {
        let read = async {
            Ok::<_, quoll::Error>((api.runs().parallel().await?, api.runs().list().await?))
        };

        match read.await {
            Ok((parallel, runs)) => {
                let workflows = followed(&runs);

                store::set_parallel(parallel);
                store::set_runs(runs);
                store::set_feed(Feed::Live);
                return read_workflows(api, workflows).await;
            }
            Err(error) if is_refused(&error) => return token::refused(&said(&error)),
            Err(error) => store::set_feed(Feed::Lost(said(&error))),
        }

        timer(AGAIN).await;
    }
}

/// Reads the run `name` again, which has left the list when flow does not find it, then its workflow when the store
/// lacks it or has one that cannot show the run, older than its file. A read of the run that fails reads everything
/// again, so that no change is missed.
async fn read_run(api: &ApiClient, name: String) {
    match api.runs().show(name.clone()).await {
        Ok(detail) => {
            let workflow = detail.run.workflow.clone();
            let stale =
                !store::workflow(&workflow).is_some_and(|known| runs::shows(&known, &detail.run));

            store::set_run(&name, Some(detail.run));

            if stale {
                read_workflows(api, vec![workflow]).await;
            }
        }
        Err(error) if error.status().is_some_and(|status| status.as_u16() == 404) => {
            store::set_run(&name, None);
        }
        Err(error) if is_refused(&error) => token::refused(&said(&error)),
        Err(_) => read_all(api).await,
    }
}

/// The names of the workflows that `runs` follow, each once.
fn followed(runs: &[Run]) -> Vec<String> {
    let mut names: Vec<String> = runs.iter().map(|run| run.workflow.clone()).collect();

    names.sort_unstable();
    names.dedup();
    names
}

/// Reads each of the workflows `names` into the store, as their files are now. A read that fails leaves the store as it
/// was, and the stream as it is: a workflow that the store lacks has no map, and the next change of one of its runs
/// reads it again.
async fn read_workflows(api: &ApiClient, names: Vec<String>) {
    for name in names {
        match api.workflows().show(name.clone()).await {
            Ok(workflow) => store::set_workflow(workflow),
            Err(error) if is_refused(&error) => return token::refused(&said(&error)),
            Err(error) => log::warn!("the workflow {name} is not read: {}", said(&error)),
        }
    }
}

/// Reads the places again, or everything when that fails.
async fn read_parallel(api: &ApiClient) {
    match api.runs().parallel().await {
        Ok(parallel) => store::set_parallel(parallel),
        Err(error) if is_refused(&error) => token::refused(&said(&error)),
        Err(_) => read_all(api).await,
    }
}

/// Tells the user of a call that flow refused or did not answer: a refused token asks for another one, and any other
/// refusal is a toast, as flow says it.
pub(crate) fn refusal(error: &quoll::Error) {
    match is_refused(error) {
        true => token::refused(&said(error)),
        false => refused(said(error)),
    }
}

/// Whether flow refused the token of a page: the user gives another one. A window that was launched with its client
/// has no other token to give, so it calls again.
pub(crate) fn is_refused(error: &quoll::Error) -> bool {
    !address::launched() && error.status().is_some_and(|status| status.as_u16() == 401)
}

/// An error as the UI shows it: the status and the detail of a problem, or what went wrong.
pub(crate) fn said(error: &quoll::Error) -> String {
    let detail = error.detail().and_then(|problem| problem.detail());

    match (error.status(), detail) {
        (Some(status), Some(detail)) => format!("{status}: {detail}"),
        _ => error.to_string(),
    }
}
