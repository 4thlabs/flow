//! What feeds the store from flow: the client, once flow answers it, then the runs, their places and their changes,
//! from the stream of the runs, the run open and its story, from its journal, and the workflows that the runs follow.

use std::collections::BTreeSet;
use std::pin::pin;
use std::time::Duration;

use flow_api::{ApiClient, Change, JournalPart, Look as _, Run, Runs as _, Theme, Workflows as _};
use futures_channel::mpsc;
use futures_util::StreamExt;
use futures_util::future::{Either, select};
use nsh_core::prelude::*;
use quoll::client::{self, Followed};

use crate::components::refused;
use crate::store::{self, Feed};
use crate::{address, runs, token};

/// The wait before flow is called again, when it did not answer.
const AGAIN: Duration = Duration::from_secs(1);

/// How many entries of its journal the story of a run reads at a time.
const STORY: i64 = 20;

/// What the task of the stream is asked to read, beside the changes of the stream.
#[derive(Debug)]
pub(crate) enum Ask {
    /// The run open, or none.
    Open(Option<String>),
    /// The entries of the journal of the run open before the first one read.
    Older,
    /// The places, once no change of them is on its way: what was read of them meanwhile was left out.
    Places,
}

/// What the story asks the task of the stream to read: the root provides it with that task, none before flow has
/// answered. A part takes it with `use_context::<Reader>()`.
#[derive(Debug, Clone)]
pub(crate) struct Reader(mpsc::UnboundedSender<Ask>);

impl Reader {
    /// A reader whose reads go nowhere, for the scene of the tests, which has no flow to read.
    #[cfg(test)]
    pub(crate) fn idle() -> Self {
        Self(mpsc::unbounded().0)
    }

    /// Asks for the entries of the journal of the run open before the first one read: they come before it.
    pub(crate) fn older(&self) {
        // Refused once the task has ended, and the view with it: nothing is left to read.
        let _ = self.0.unbounded_send(Ask::Older);
    }
}

/// The client of flow, which sends `token`, and the theme of flow, once flow has answered it. Until then, the store
/// says why it did not, and flow is called again after a wait.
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
/// its task ends with it, and the stream it reads with it. The task alone reads what the store holds and sets where the
/// stream is, one read at a time, so that no answer overtakes a newer one. It reads the run open, and its story, as it
/// opens, and again each time it reads everything. It reads the places again once the changes of them that the user
/// asks for have ended, and goes on meanwhile. It provides the `Reader` that asks it for older entries of that story.
pub(crate) fn follow(api: ApiClient) {
    let (reads, mut asked) = mpsc::unbounded();
    let open = computed(|| store::open_run().map(|run| run.name));
    let (opened, changed) = (reads.clone(), reads.clone());

    // A change that the shell before this one waited for ended with it.
    store::end_change();
    provide_context(Reader(reads));
    effect(move || {
        // Refused once the task has ended, and the view with it: nothing is left to read.
        let _ = opened.unbounded_send(Ask::Open(open.get()));
    });
    effect(move || {
        // Refused or with no answer too: flow may have taken the change, or another client made one meanwhile.
        if store::changes().is_some_and(|asked| asked > 0) {
            let _ = changed.unbounded_send(Ask::Places);
        }
    });

    spawn(async move {
        loop {
            let events = api.clone();
            let mut changes = pin!(client::follow(async move || events.runs().events().await));

            loop {
                let followed = match select(changes.next(), asked.next()).await {
                    Either::Left((Some(followed), _)) => followed,
                    Either::Left((None, _)) => break,
                    // Read now only while live: reading everything reads the run open too.
                    Either::Right((Some(ask), _)) if store::feed() == Feed::Live => {
                        match ask {
                            Ask::Open(Some(name)) => {
                                if let Err(error) = show(&api, name).await {
                                    failed(&api, &error).await;
                                }
                            }
                            Ask::Open(None) => {}
                            Ask::Older => read_older(&api).await,
                            Ask::Places => read_parallel(&api).await,
                        }

                        continue;
                    }
                    Either::Right((Some(_), _)) => continue,
                    Either::Right((None, _)) => return,
                };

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

/// Reads the places, the runs and the run open until they are read: the UI is live only then. Then it reads again each
/// workflow that the runs follow, as their files may have changed meanwhile. The stream waits meanwhile, and keeps its
/// changes.
async fn read_all(api: &ApiClient) {
    loop {
        let read = async {
            let since = store::changes();
            let parallel = api.runs().parallel().await?;
            let runs = api.runs().list().await?;
            let workflows = followed(&runs);

            store::read_parallel(since, parallel);
            store::set_runs(runs);

            if let Some(run) = store::open_run() {
                show(api, run.name).await?;
            }

            Ok::<_, quoll::Error>(workflows)
        };

        match read.await {
            Ok(workflows) => {
                store::set_feed(Feed::Live);
                return read_workflows(api, workflows).await;
            }
            Err(error) if is_refused(&error) => return token::refused(&said(&error)),
            Err(error) => store::set_feed(Feed::Lost(said(&error))),
        }

        timer(AGAIN).await;
    }
}

/// Reads the run `name`, which the stream says changed, then its workflow when the store lacks it or has one that
/// cannot show the run, older than its file.
async fn read_run(api: &ApiClient, name: String) {
    match show(api, name.clone()).await {
        Ok(Some(run)) => {
            let stale =
                !store::workflow(&run.workflow).is_some_and(|known| runs::shows(&known, &run));
            let workflow = run.workflow.clone();

            store::set_run(&name, Some(run));

            if stale {
                read_workflows(api, vec![workflow]).await;
            }
        }
        Ok(None) => {}
        Err(error) => failed(api, &error).await,
    }
}

/// What follows a read of a run that fails, for `error`: the UI asks for another token when flow refused it, else it
/// reads everything again, so that no change is missed.
async fn failed(api: &ApiClient, error: &quoll::Error) {
    match is_refused(error) {
        true => token::refused(&said(error)),
        false => read_all(api).await,
    }
}

/// Reads the run `name`, and keeps what flow shows of it, and its story, when it is the one open: gives it, or none
/// when flow does not find it, and it leaves the list. A story that does not read keeps nothing else from being live.
/// The run itself stays as it is among the runs: a read is no change of it, which would make its panels read flow
/// again, and the stream tells each change.
///
/// # Errors
///
/// When flow does not answer, or refuses for another reason than a run it does not find.
async fn show(api: &ApiClient, name: String) -> Result<Option<Run>, quoll::Error> {
    match api.runs().show(name.clone()).await {
        Ok(detail) => {
            let run = detail.run.clone();

            store::set_detail(detail);

            if store::open_run().is_some_and(|run| run.name == name) {
                tell(&name, read_story(api, &name).await);
            }

            Ok(Some(run))
        }
        Err(error) if error.status().is_some_and(|status| status.as_u16() == 404) => {
            store::set_run(&name, None);
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// The runs whose story did not read, which the user was told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Unread(BTreeSet<String>);

/// Tells the user of `read`, a read of the story of the run `name`, when it failed: once for a run, until its story
/// reads again, as it is read at each change of the run. A refused token is always said, as it asks for another one.
fn tell(name: &str, read: Result<(), quoll::Error>) {
    let unread = global::<Unread>();

    match read {
        Ok(()) => unread.update(|unread| {
            unread.0.remove(name);
        }),
        Err(error) => {
            if is_refused(&error) || unread.with_untracked(|unread| !unread.0.contains(name)) {
                refusal(&error);
            }

            unread.update(|unread| {
                unread.0.insert(name.to_owned());
            });
        }
    }
}

/// Reads the entries of the journal of the run `name` that are not read yet: those after the last one read, or the last
/// `STORY` of them when none is.
///
/// # Errors
///
/// When flow does not answer, or refuses.
async fn read_story(api: &ApiClient, name: &str) -> Result<(), quoll::Error> {
    let (from, to) = match store::story_ends(name) {
        Some((_, last)) => (last + 1, i64::MAX),
        None => {
            let index = journal(api, name, None, None).await?.index;
            let last = index.last().map_or(0, |line| line.n);

            ((last - STORY + 1).max(1), last)
        }
    };
    let entries = match from <= to {
        true => journal(api, name, Some(from), Some(to)).await?.entries,
        false => Vec::new(),
    };

    store::keep_story(name, entries);
    Ok(())
}

/// Reads the `STORY` entries of the journal of the run open before the first one read, which come before it, when
/// there are. A failure is a toast, as a refusal of flow.
async fn read_older(api: &ApiClient) {
    let Some(name) = store::open_run().map(|run| run.name) else {
        return;
    };
    let Some((first, _)) = store::story_ends(&name).filter(|(first, _)| *first > 1) else {
        return;
    };

    match journal(api, &name, Some((first - STORY).max(1)), Some(first - 1)).await {
        Ok(part) => store::keep_story(&name, part.entries),
        Err(error) => refusal(&error),
    }
}

/// The journal of the run `name`, as the route `journal` gives it with `from` and `to`, all its parts in one: flow
/// gives 32 KiB at a time.
///
/// # Errors
///
/// When flow does not answer, or refuses.
async fn journal(
    api: &ApiClient,
    name: &str,
    mut from: Option<i64>,
    to: Option<i64>,
) -> Result<JournalPart, quoll::Error> {
    let mut whole = JournalPart::default();

    loop {
        let part = api
            .runs()
            .journal(name.to_owned(), from, to, Vec::new())
            .await?;

        whole.index.extend(part.index);
        whole.entries.extend(part.entries);

        let Some(next) = part.next else {
            return Ok(whole);
        };

        from = Some(next);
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
    let since = store::changes();

    match api.runs().parallel().await {
        Ok(parallel) => store::read_parallel(since, parallel),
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

#[cfg(test)]
mod tests;
