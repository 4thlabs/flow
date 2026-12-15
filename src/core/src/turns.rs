//! The turns of the agents: which ones have given a report, and are not over yet.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::timeout;

/// How a turn of an agent ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Turn {
    /// The agent waits for something that it started, whose end wakes it.
    Waits,
    /// Nothing wakes it any more.
    Over {
        /// Its last words.
        words: String,
    },
    /// Its program could not go on.
    Cut {
        /// What it says of it.
        why: String,
    },
}

/// The longest that flow waits for the end of a turn, which nothing tells when the maintainer cuts it, or while flow is
/// not there.
const LONGEST: Duration = Duration::from_secs(20);

/// The conversations whose turn under way has given a report. flow writes to them once it is over: an agent may read a
/// message in the turn under way or in the next one, and nothing tells which.
#[derive(Debug, Clone, Default)]
pub struct Turns(Arc<watch::Sender<BTreeSet<String>>>);

impl Turns {
    /// The turn under way of `conversation` has given a report.
    pub(crate) fn reported(&self, conversation: &str) {
        self.0.send_modify(|reported| {
            reported.insert(conversation.to_owned());
        });
    }

    /// The turn of `conversation` is over. Says whether it had given a report: there is then nothing to ask.
    pub fn end(&self, conversation: &str) -> bool {
        self.0
            .send_if_modified(|reported| reported.remove(conversation))
    }

    /// Waits until the turn of `conversation` that has given a report is over, if there is one.
    pub(crate) async fn ended(&self, conversation: &str) {
        let mut reported = self.0.subscribe();
        let over = async {
            // The sender is here: it cannot fail.
            let _ = reported
                .wait_for(|reported| !reported.contains(conversation))
                .await;
        };

        if timeout(LONGEST, over).await.is_err() {
            self.end(conversation);
        }
    }
}
