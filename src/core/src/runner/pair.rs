//! [`Pair`]: two runners as one, each known by its name, so that a run goes on with the runner that started it, whatever
//! the runner of new runs is now.

use std::path::{Path, PathBuf};

use flow_api::ConversationPart;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use uuid::Uuid;

use super::{Runner, RunnerError, Start};
use crate::conversation::Reading;

/// One of the two runners of a [`Pair`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// The first one, which has the runs kept with no runner.
    First,
    /// The second one.
    Second,
}

/// Two runners as one. A new run takes the one of [`Pair::new`], and keeps its name: [`Runner::of_kind`] then binds the
/// pair to it, when the run is opened again. A pair that is not bound makes the worktrees and starts the agents with
/// the runner of new runs. Whatever it is bound to, it reaches an agent with the runner that started it, which the
/// agent's [`Paired`] names.
#[derive(Debug, Clone)]
pub struct Pair<A, B> {
    first: (String, A),
    second: (String, B),
    /// The runner of new runs.
    new: Side,
    /// The runner of a run, once [`Runner::of_kind`] has bound the pair to it.
    bound: Option<Side>,
}

/// An agent of a [`Pair`]: the name of its runner, and its session as that runner keeps it. It is read by its runner
/// only when the pair reaches the agent, as the name of a runner is a value, which no type tells: so a run still finds
/// its runner when the order of the two has changed.
///
/// It is kept as `{"runner": name, "session": session}`. A session kept with no name, before flow had two runners, is
/// one of the runner of its run, which the pair is bound to, or else of the first runner, and is kept as it was: a
/// session of its own that has exactly these two keys, the first a text, would be taken for a name and a session.
#[derive(Debug, Clone, PartialEq)]
pub struct Paired {
    runner: Option<String>,
    session: Value,
}

/// A [`Paired`] read by its runner.
enum Opened<A, B> {
    First(A),
    Second(B),
}

/// The keys of a [`Paired`] that has a name.
#[derive(Serialize)]
struct Named<'a> {
    runner: &'a str,
    session: &'a Value,
}

impl<A: Runner, B: Runner> Pair<A, B> {
    /// The runners `first` and `second`, each with its name, and `new`, the one of new runs.
    ///
    /// # Panics
    ///
    /// When the two have the same name: a run could not tell which one it has.
    pub fn new(first: (String, A), second: (String, B), new: Side) -> Self {
        assert_ne!(
            first.0, second.0,
            "the two runners of a pair have a name each"
        );

        Self {
            first,
            second,
            new,
            bound: None,
        }
    }

    /// The runner that makes the worktrees and starts the agents: the one of the run, else the one of new runs.
    fn at_work(&self) -> Side {
        self.bound.unwrap_or(self.new)
    }

    fn name(&self, side: Side) -> &str {
        match side {
            Side::First => &self.first.0,
            Side::Second => &self.second.0,
        }
    }

    fn side(&self, kind: &str) -> Result<Side, RunnerError> {
        match kind {
            _ if kind == self.first.0 => Ok(Side::First),
            _ if kind == self.second.0 => Ok(Side::Second),
            _ => Err(RunnerError::unknown(kind)),
        }
    }

    /// `paired`, read by its runner.
    fn open(&self, paired: &Paired) -> Result<Opened<A::Session, B::Session>, RunnerError> {
        let side = match &paired.runner {
            Some(kind) => self.side(kind)?,
            None => self.bound.unwrap_or(Side::First),
        };

        match side {
            Side::First => read(self.name(side), &paired.session).map(Opened::First),
            Side::Second => read(self.name(side), &paired.session).map(Opened::Second),
        }
    }
}

impl<A: Runner, B: Runner> Pair<A, B> {
    /// The agent that a cut start of `conversation` in `worktree` left, as the runner of `side` finds it.
    async fn find_on(
        &self,
        side: Side,
        worktree: &Path,
        conversation: &str,
    ) -> Result<Option<Paired>, RunnerError> {
        let kind = self.name(side);

        match side {
            Side::First => match self.first.1.find(worktree, conversation).await? {
                Some(session) => pair(kind, &self.first.1, session).await.map(Some),
                None => Ok(None),
            },
            Side::Second => match self.second.1.find(worktree, conversation).await? {
                Some(session) => pair(kind, &self.second.1, session).await.map(Some),
                None => Ok(None),
            },
        }
    }
}

/// The session that `session` keeps for the runner `kind`.
fn read<S: DeserializeOwned>(kind: &str, session: &Value) -> Result<S, RunnerError> {
    serde_json::from_value(session.clone()).map_err(|error| RunnerError::Refused {
        code: "unknown_session".to_owned(),
        message: format!("the runner {kind:?} cannot read the session {session}: {error}"),
    })
}

/// `session`, which `runner`, called `kind`, has just started, as a [`Paired`]. One that cannot be kept is stopped, as
/// flow could not reach it.
async fn pair<R: Runner>(
    kind: &str,
    runner: &R,
    session: R::Session,
) -> Result<Paired, RunnerError> {
    let error = match serde_json::to_value(&session) {
        Ok(value) => {
            return Ok(Paired {
                runner: Some(kind.to_owned()),
                session: value,
            });
        }
        Err(error) => error,
    };
    let why = format!("its session cannot be kept: {error}");

    match runner.stop(&session).await {
        Ok(()) => Err(RunnerError::Start(why)),
        Err(stop) => Err(RunnerError::NoAnswer(format!(
            "{why}, and it may still run: {stop}"
        ))),
    }
}

impl<A: Runner, B: Runner> Runner for Pair<A, B> {
    type Session = Paired;

    async fn make_worktree(&self, repo: &str, name: &str) -> Result<PathBuf, RunnerError> {
        match self.at_work() {
            Side::First => self.first.1.make_worktree(repo, name).await,
            Side::Second => self.second.1.make_worktree(repo, name).await,
        }
    }

    async fn remove_worktree(&self, worktree: &Path) -> Result<(), RunnerError> {
        match self.at_work() {
            Side::First => self.first.1.remove_worktree(worktree).await,
            Side::Second => self.second.1.remove_worktree(worktree).await,
        }
    }

    async fn start(&self, start: Start<'_>) -> Result<Paired, RunnerError> {
        let side = self.at_work();
        let kind = self.name(side);

        match side {
            Side::First => pair(kind, &self.first.1, self.first.1.start(start).await?).await,
            Side::Second => pair(kind, &self.second.1, self.second.1.start(start).await?).await,
        }
    }

    // Both are asked: a start that was cut is stopped whatever runner has it.
    async fn find(
        &self,
        worktree: &Path,
        conversation: &str,
    ) -> Result<Option<Paired>, RunnerError> {
        let Some(bound) = self.bound else {
            let first = self.find_on(Side::First, worktree, conversation).await;

            if let Ok(Some(found)) = first {
                return Ok(Some(found));
            }

            let second = self.find_on(Side::Second, worktree, conversation).await;

            return match second {
                Ok(Some(found)) => Ok(Some(found)),
                second => first.and(second),
            };
        };

        if let Some(found) = self.find_on(bound, worktree, conversation).await? {
            return Ok(Some(found));
        }

        // The runner of the run has answered: the other one may have nothing of it, and must not keep it from going on.
        let other = match bound {
            Side::First => Side::Second,
            Side::Second => Side::First,
        };

        match self.find_on(other, worktree, conversation).await {
            Ok(found) => Ok(found),
            Err(error) => {
                let kind = self.name(other);

                tracing::warn!(
                    "the runner {kind:?} cannot say whether {conversation} runs: {error}"
                );
                Ok(None)
            }
        }
    }

    async fn send(&self, session: &Paired, text: &str) -> Result<(), RunnerError> {
        match self.open(session)? {
            Opened::First(session) => self.first.1.send(&session, text).await,
            Opened::Second(session) => self.second.1.send(&session, text).await,
        }
    }

    async fn is_running(&self, session: &Paired) -> Result<bool, RunnerError> {
        match self.open(session)? {
            Opened::First(session) => self.first.1.is_running(&session).await,
            Opened::Second(session) => self.second.1.is_running(&session).await,
        }
    }

    async fn is_at_rest(&self, session: &Paired) -> Result<bool, RunnerError> {
        match self.open(session)? {
            Opened::First(session) => self.first.1.is_at_rest(&session).await,
            Opened::Second(session) => self.second.1.is_at_rest(&session).await,
        }
    }

    async fn ended(&self, session: &Paired) -> Result<(), RunnerError> {
        match self.open(session)? {
            Opened::First(session) => self.first.1.ended(&session).await,
            Opened::Second(session) => self.second.1.ended(&session).await,
        }
    }

    async fn stop(&self, session: &Paired) -> Result<(), RunnerError> {
        match self.open(session)? {
            Opened::First(session) => self.first.1.stop(&session).await,
            Opened::Second(session) => self.second.1.stop(&session).await,
        }
    }

    fn kind(&self) -> Option<&str> {
        Some(self.name(self.at_work()))
    }

    fn of_kind(&self, kind: Option<&str>) -> Result<Self, RunnerError> {
        let side = match kind {
            Some(kind) => self.side(kind)?,
            None => Side::First,
        };

        Ok(Self {
            bound: Some(side),
            ..self.clone()
        })
    }

    // One that cannot be read is not taken on again: its run is paused, as for any other runner.
    fn ends_with_flow(&self, session: &Paired) -> bool {
        match self.open(session) {
            Ok(Opened::First(session)) => self.first.1.ends_with_flow(&session),
            Ok(Opened::Second(session)) => self.second.1.ends_with_flow(&session),
            Err(_) => false,
        }
    }

    async fn why_ended(&self, session: &Paired) -> Option<String> {
        match self.open(session) {
            Ok(Opened::First(session)) => self.first.1.why_ended(&session).await,
            Ok(Opened::Second(session)) => self.second.1.why_ended(&session).await,
            Err(error) => Some(error.to_string()),
        }
    }

    // As a worktree: the runner of the run reads its conversations.
    async fn read(
        &self,
        worktree: &Path,
        id: Uuid,
        reading: Reading,
    ) -> Result<ConversationPart, RunnerError> {
        match self.at_work() {
            Side::First => self.first.1.read(worktree, id, reading).await,
            Side::Second => self.second.1.read(worktree, id, reading).await,
        }
    }
}

impl Serialize for Paired {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.runner {
            Some(runner) => Named {
                runner,
                session: &self.session,
            }
            .serialize(serializer),
            None => self.session.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Paired {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;

        let named = match &value {
            Value::Object(keys) if keys.len() == 2 => keys
                .get("runner")
                .and_then(Value::as_str)
                .zip(keys.get("session")),
            _ => None,
        };

        let (runner, session) = match named {
            Some((runner, session)) => (Some(runner.to_owned()), session.clone()),
            None => (None, value),
        };

        Ok(Self { runner, session })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A runner whose agents are numbers, which tells what it was asked.
    #[derive(Debug, Clone, Default)]
    struct Fake {
        calls: Arc<Mutex<Vec<String>>>,
        /// The agent that a cut start left, and whether it cannot say.
        found: Option<Result<u32, RunnerError>>,
        ends: bool,
    }

    impl Fake {
        fn calls(&self) -> Vec<String> {
            std::mem::take(&mut self.calls.lock().expect("the calls"))
        }

        fn call(&self, call: String) {
            self.calls.lock().expect("the calls").push(call);
        }
    }

    impl Runner for Fake {
        type Session = u32;

        async fn make_worktree(&self, repo: &str, _: &str) -> Result<PathBuf, RunnerError> {
            self.call(format!("make {repo}"));
            Ok(PathBuf::from("/w"))
        }

        async fn remove_worktree(&self, _: &Path) -> Result<(), RunnerError> {
            self.call("remove".to_owned());
            Ok(())
        }

        async fn start(&self, _: Start<'_>) -> Result<u32, RunnerError> {
            unreachable!("the tests of the runs start agents")
        }

        async fn find(&self, _: &Path, _: &str) -> Result<Option<u32>, RunnerError> {
            self.call("find".to_owned());
            self.found.clone().transpose()
        }

        async fn send(&self, session: &u32, text: &str) -> Result<(), RunnerError> {
            self.call(format!("send {session} {text}"));
            Ok(())
        }

        async fn is_running(&self, session: &u32) -> Result<bool, RunnerError> {
            self.call(format!("is running {session}"));
            Ok(true)
        }

        async fn is_at_rest(&self, _: &u32) -> Result<bool, RunnerError> {
            Ok(false)
        }

        async fn ended(&self, _: &u32) -> Result<(), RunnerError> {
            Ok(())
        }

        async fn stop(&self, session: &u32) -> Result<(), RunnerError> {
            self.call(format!("stop {session}"));
            Ok(())
        }

        fn ends_with_flow(&self, _: &u32) -> bool {
            self.ends
        }

        async fn read(
            &self,
            _: &Path,
            id: Uuid,
            _: Reading,
        ) -> Result<ConversationPart, RunnerError> {
            self.call(format!("read {id}"));
            Ok(ConversationPart {
                entries: Vec::new(),
                first: 0,
                next: 0,
                more: false,
            })
        }

        async fn why_ended(&self, session: &u32) -> Option<String> {
            Some(format!("{session} exited"))
        }
    }

    fn pair(new: Side) -> (Pair<Fake, Fake>, Fake, Fake) {
        let (one, two) = (Fake::default(), Fake::default());
        let pair = Pair::new(
            ("one".to_owned(), one.clone()),
            ("two".to_owned(), two.clone()),
            new,
        );

        (pair, one, two)
    }

    fn paired(text: &str) -> Paired {
        serde_json::from_str(text).expect("a session")
    }

    #[tokio::test]
    async fn a_pair_works_with_the_runner_of_new_runs_until_it_is_bound() {
        let (pair, one, two) = pair(Side::Second);

        assert_eq!(pair.kind(), Some("two"));
        pair.make_worktree("r", "b").await.expect("it is made");
        assert_eq!(
            (one.calls(), two.calls()),
            (vec![], vec!["make r".to_owned()])
        );

        for (kind, name, calls) in [
            (None, "one", ["make r", "remove"]),
            (Some("one"), "one", ["make r", "remove"]),
        ] {
            let bound = pair.of_kind(kind).expect("it has it");

            assert_eq!(bound.kind(), Some(name));
            bound.make_worktree("r", "b").await.expect("it is made");
            bound
                .remove_worktree(Path::new("/w"))
                .await
                .expect("it is removed");
            assert_eq!(
                (one.calls(), two.calls()),
                (calls.map(str::to_owned).to_vec(), vec![])
            );
        }

        let error = pair.of_kind(Some("three")).expect_err("it has none");

        assert!(
            matches!(&error, RunnerError::Refused { code, .. } if code == "unknown_runner"),
            "{error}"
        );
    }

    #[tokio::test]
    async fn a_conversation_is_read_by_the_runner_of_the_run_else_of_new_runs() {
        let (pair, one, two) = pair(Side::Second);
        let id = Uuid::nil();
        let read = [format!("read {id}")];

        pair.read(Path::new("/w"), id, Reading::Last)
            .await
            .expect("it is read");
        assert_eq!((one.calls(), two.calls()), (vec![], read.to_vec()));

        let bound = pair.of_kind(Some("one")).expect("it has it");

        bound
            .read(Path::new("/w"), id, Reading::From(0))
            .await
            .expect("it is read");
        assert_eq!((one.calls(), two.calls()), (read.to_vec(), vec![]));
    }

    #[tokio::test]
    async fn an_agent_is_reached_by_the_runner_that_its_session_names() {
        let (pair, one, two) = pair(Side::First);
        // Bound to the other one: the session decides.
        let bound = pair.of_kind(Some("one")).expect("it has it");

        bound
            .send(&paired(r#"{"runner":"two","session":4}"#), "x")
            .await
            .expect("it is sent");
        assert_eq!(
            (one.calls(), two.calls()),
            (vec![], vec!["send 4 x".to_owned()])
        );

        // Kept before flow had two runners: the first.
        assert!(bound.is_running(&paired("5")).await.expect("it says"));
        assert_eq!(
            (one.calls(), two.calls()),
            (vec!["is running 5".to_owned()], vec![])
        );

        let error = bound
            .stop(&paired(r#"{"runner":"three","session":4}"#))
            .await
            .expect_err("none");

        assert!(
            matches!(&error, RunnerError::Refused { code, .. } if code == "unknown_runner"),
            "{error}"
        );

        let error = bound
            .stop(&paired(r#"{"runner":"two","session":"x"}"#))
            .await
            .expect_err("not a number");

        assert!(
            matches!(&error, RunnerError::Refused { code, .. } if code == "unknown_session"),
            "{error}"
        );
    }

    #[tokio::test]
    async fn a_run_finds_its_runner_when_the_order_of_the_two_changed() {
        let (one, two) = (
            Fake::default(),
            Fake {
                ends: true,
                ..Fake::default()
            },
        );
        let pair = Pair::new(
            ("one".to_owned(), one.clone()),
            ("two".to_owned(), two.clone()),
            Side::First,
        );
        let swapped = Pair::new(
            ("two".to_owned(), two.clone()),
            ("one".to_owned(), one.clone()),
            Side::First,
        );
        let session = paired(r#"{"runner":"two","session":3}"#);

        for pair in [pair, swapped] {
            assert!(pair.ends_with_flow(&session));
            pair.stop(&session).await.expect("it stops");
            assert_eq!(
                (one.calls(), two.calls()),
                (vec![], vec!["stop 3".to_owned()])
            );
        }
    }

    #[test]
    fn a_session_is_kept_with_the_name_of_its_runner() {
        let named = paired(r#"{"runner":"two","session":{"a":1}}"#);

        assert_eq!(named.runner.as_deref(), Some("two"));
        assert_eq!(
            serde_json::to_string(&named).expect("JSON"),
            r#"{"runner":"two","session":{"a":1}}"#
        );

        // As it was kept before.
        for old in [
            r#"{"handle":"h","pane":"p"}"#,
            r#"{"runner":1,"session":2}"#,
            "7",
        ] {
            let session = paired(old);

            assert_eq!(session.runner, None, "{old}");
            assert_eq!(serde_json::to_string(&session).expect("JSON"), old);
        }
    }

    #[tokio::test]
    async fn a_cut_start_is_found_whatever_runner_has_it() {
        let (one, two) = (
            Fake {
                found: Some(Err(RunnerError::NoAnswer("busy".to_owned()))),
                ..Fake::default()
            },
            Fake {
                found: Some(Ok(8)),
                ..Fake::default()
            },
        );
        let pair = Pair::new(
            ("one".to_owned(), one.clone()),
            ("two".to_owned(), two.clone()),
            Side::First,
        );
        let found = pair
            .find(Path::new("/w"), "1-write")
            .await
            .expect("it is found");

        assert_eq!(found, Some(paired(r#"{"runner":"two","session":8}"#)));
        assert_eq!(
            pair.why_ended(&found.expect("it is")).await.as_deref(),
            Some("8 exited")
        );

        // None runs, and one cannot say.
        let two = Fake::default();
        let pair = Pair::new(
            ("one".to_owned(), one),
            ("two".to_owned(), two),
            Side::First,
        );

        pair.find(Path::new("/w"), "1-write")
            .await
            .expect_err("one cannot say");
    }

    #[tokio::test]
    async fn a_pair_bound_to_a_runner_asks_it_first() {
        let failing = Fake {
            found: Some(Err(RunnerError::NoAnswer("busy".to_owned()))),
            ..Fake::default()
        };
        let pair = Pair::new(
            ("one".to_owned(), failing.clone()),
            ("two".to_owned(), Fake::default()),
            Side::First,
        );

        // The runner of the run finds none: the other one, which cannot say, does not keep it from going on.
        let bound = pair.of_kind(Some("two")).expect("it has it");
        let found = bound.find(Path::new("/w"), "1-write").await;

        assert_eq!(found, Ok(None));
        assert_eq!(failing.calls(), ["find"]);

        // The runner of the run cannot say.
        let bound = pair.of_kind(Some("one")).expect("it has it");

        bound
            .find(Path::new("/w"), "1-write")
            .await
            .expect_err("it cannot say");
    }
}
