//! A made-up flow that the scene follows: its stream, no run, and its places, whose calls it holds until the test
//! answers each of them.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::sync::{Arc, Condvar, Mutex};

use axum::body::Body;
use axum::extract::RawQuery;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use flow_api::{Api, ApiClient, Parallel};
use futures_channel::{mpsc, oneshot};
use futures_util::StreamExt;
use nsh_testing::WAIT;
use quoll::{client, server};

/// What the test answers a call: the count that flow has now, or none when it refuses.
type Answer = oneshot::Sender<Option<u32>>;

#[derive(Debug, Default)]
struct Held {
    /// The reads of the places not answered yet, oldest first.
    reads: VecDeque<Answer>,
    /// The changes of the places not answered yet, oldest first.
    changes: VecDeque<Answer>,
    /// The counts that the changes asked for, in order, answered or not, an empty one for the default.
    asked: Vec<String>,
    /// The stream, once it is followed.
    stream: Option<mpsc::UnboundedSender<String>>,
}

/// The flow, which the test and the scene share: its default is 2 runs at once.
#[derive(Debug, Clone, Default)]
pub(crate) struct Places(Arc<(Mutex<Held>, Condvar)>);

/// The same flow, not one that holds as much: the props of a scene are compared.
impl PartialEq for Places {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Places {
    /// The client of this flow, which is served in the process, with no port.
    pub(crate) fn client(&self) -> ApiClient {
        let (follows, reads, changes) = (self.clone(), self.clone(), self.clone());
        let events = move || {
            let (stream, events) = mpsc::unbounded();

            follows.with(|held| held.stream = Some(stream));

            let body = Body::from_stream(events.map(Ok::<String, Infallible>));

            std::future::ready(([(header::CONTENT_TYPE, "text/event-stream")], body))
        };
        let read = async move || answered(reads.with(|held| hold(&mut held.reads))).await;
        let change = async move |RawQuery(query): RawQuery| {
            let answer = changes.with(|held| {
                let count = query.as_deref().and_then(|query| query.split('=').nth(1));

                held.asked.push(count.unwrap_or_default().to_owned());
                hold(&mut held.changes)
            });

            answered(answer).await
        };
        let router = Router::new()
            .route("/api/events", get(events))
            .route(
                "/api/runs",
                get(|| std::future::ready(Json([(); 0].as_slice()))),
            )
            .route("/api/parallel", get(read).put(change));
        let served = server::builder()
            .in_process(router)
            .expect("a runtime for the made-up flow");

        client::builder()
            .build::<Api>(&served)
            .expect("a client of the made-up flow")
    }

    /// Tells `change` on the stream, as flow writes it, such as `{"kind":"parallel"}`.
    pub(crate) fn tell(&self, change: &str) {
        self.with(|held| {
            let stream = held.stream.as_ref().expect("the scene follows the stream");

            stream
                .unbounded_send(format!("data: {change}\n\n"))
                .expect("the scene still follows it");
        });
    }

    /// Waits until a read of the places is held.
    pub(crate) fn wait_read(&self) -> Result<(), String> {
        self.wait("read of the places", |held| !held.reads.is_empty())
    }

    /// Waits until a change of the places is held, and gives the counts that they asked for so far, in order.
    pub(crate) fn wait_change(&self) -> Result<Vec<String>, String> {
        self.wait("change of the places", |held| !held.changes.is_empty())?;
        Ok(self.with(|held| held.asked.clone()))
    }

    /// Answers the oldest read held with `count`.
    pub(crate) fn answer_read(&self, count: u32) {
        let read = self.with(|held| held.reads.pop_front());

        give(read, Some(count));
    }

    /// Answers the oldest change held with `count`, or refuses it with none.
    pub(crate) fn answer_change(&self, count: Option<u32>) {
        let change = self.with(|held| held.changes.pop_front());

        give(change, count);
    }

    fn with<T>(&self, f: impl FnOnce(&mut Held) -> T) -> T {
        let (held, changed) = &*self.0;
        let given = f(&mut held.lock().expect("no panic with the calls"));

        changed.notify_all();
        given
    }

    /// Waits for a call, named `what`. The engine does not: it looks again only as the screen changes.
    fn wait(&self, what: &str, is_held: impl Fn(&Held) -> bool) -> Result<(), String> {
        let (held, changed) = &*self.0;
        let held = held.lock().expect("no panic with the calls");
        let (_held, waited) = changed
            .wait_timeout_while(held, WAIT, |held| !is_held(held))
            .expect("no panic with the calls");

        match waited.timed_out() {
            true => Err(format!("no {what} came")),
            false => Ok(()),
        }
    }
}

/// Holds one more call in `calls`: what it waits for.
fn hold(calls: &mut VecDeque<Answer>) -> oneshot::Receiver<Option<u32>> {
    let (answer, answered) = oneshot::channel();

    calls.push_back(answer);
    answered
}

/// Gives `count` to a call that is held.
fn give(call: Option<Answer>, count: Option<u32>) {
    call.expect("a call is held")
        .send(count)
        .expect("the call still waits");
}

/// The answer of flow to a call, once the test gives it.
async fn answered(answer: oneshot::Receiver<Option<u32>>) -> axum::response::Response {
    match answer.await.ok().flatten() {
        Some(count) => Json(Parallel { count, default: 2 }).into_response(),
        None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
