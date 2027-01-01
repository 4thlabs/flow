//! Goes through runs with a made-up runner, which starts no agent.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use flow_api::{
    By, Change, Changes, ConversationEntry, ConversationEvent, ConversationPart, Edited,
    EditedFile, FileChange, Outcome, Piece, Point, Report, Said,
};
use flow_core::journal::{MAINTAINER, What};
use flow_core::run::{Opening, RunError, Status};
use flow_core::runner::{RunnerError, Start};
use flow_core::turns::Turn;
use flow_core::workflow::{Loaded, list};
use flow_core::{ChangesError, Journal, News, Reading, Run, Runner, Runs};
use tempfile::TempDir;
use tokio::sync::Notify;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::TryRecvError;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::time::Instant;
use uuid::Uuid;

/// A workflow where `writer` keeps its conversation, and `reader` does not.
const WORKFLOW: &str = r#"
description = "Writes."
first = "Write"

[let]
wrong = "report.points.filter(p, p.kind == 'finding')"

[agents]
writer = { cli = "claude", model = "opus", effort = "high", stateless = false, system = ["rules.md"] }
reader = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer" }
mend  = { prompt = "mend.md", agent = "writer" }
read  = { prompt = "read.md", agent = "reader" }

[state.Write]
do = "write"
next = [{ id = "W", to = "Read" }]

[state.Read]
do = "read"
next = [
  { id = "R1", if = "size(wrong) > 0", to = "Mend" },
  { id = "R2", to = "End" },
]

[state.Mend]
do = "mend"
next = [{ id = "M", to = "Read" }]

[state.End]

[points.finding]
about = "Something to fix."
keys = { text = "text: What is wrong.", id = "text: Its name." }

[points.follow_up]
about = "Something seen outside the task."
keys = { text = "text: What was seen." }
"#;

/// The most entries that a part of a conversation of the [`Stage`] holds.
const PART: usize = 3;

/// A runner whose agents do nothing. An agent is its number, from 1.
#[derive(Debug, Clone, Default)]
struct Stage {
    scene: Arc<Mutex<Scene>>,
    /// A slow stage begins to start an agent, or to tell whether one is at rest.
    begins: Arc<Notify>,
    /// It may go on.
    goes_on: Arc<Notify>,
    /// An agent ended.
    ends: Arc<Notify>,
    /// An agent was sent a message.
    sends: Arc<Notify>,
}

#[derive(Debug, Default)]
struct Scene {
    /// What was asked since the last look.
    calls: Vec<String>,
    started: u32,
    /// The id of the conversation of each start, and whether it was to go on with it.
    ids: Vec<(Uuid, bool)>,
    there: BTreeSet<u32>,
    /// The agents at rest. A message wakes them.
    at_rest: BTreeSet<u32>,
    /// Whether the runner cannot say, the next time, if an agent is at rest.
    is_unsure: bool,
    /// Until when the runner takes an agent at rest for one at work, as it was before.
    late_until: Option<Instant>,
    /// Whether the runner cannot tell, the next time, when an agent ends.
    wait_fails: bool,
    /// Whether the runner cannot tell, the next time, whether an agent runs.
    running_fails: bool,
    /// The agents that cannot be stopped.
    stubborn: BTreeSet<u32>,
    /// Why the next message fails, once its agent has it.
    send_fails: Option<RunnerError>,
    /// Whether each start, each look at an agent at rest, and the end of each message waits for `goes_on`.
    is_slow: bool,
    /// Why the next starts fail, the first one first.
    fails: Vec<RunnerError>,
    /// Whether the next start has its process before it waits or fails: one that lives on when the start is cut or
    /// gives no answer.
    is_early: bool,
    /// The process of each conversation, by its name.
    names: BTreeMap<String, u32>,
    /// Whether the runner cannot say, the next time, which agent a start left.
    find_fails: bool,
    /// The worktree that it makes, when it can.
    worktree: Option<PathBuf>,
    /// Whether the worktree holds changes.
    is_dirty: bool,
    /// The conversation kept under each id, as its program keeps it: a process that goes on with one adds to it.
    conversations: BTreeMap<Uuid, Vec<ConversationEvent>>,
    /// The id of the conversation of each process.
    kept: BTreeMap<u32, Uuid>,
    /// The worktree of each read of a conversation.
    reads: Vec<PathBuf>,
}

impl Scene {
    /// Has a new process of `start`, with `prompt` and the files of its agent's own in `system`.
    fn count(&mut self, start: &Start<'_>, prompt: &str, system: Option<&str>) -> u32 {
        self.started += 1;
        self.ids.push((start.id, start.resume));

        let session = self.started;

        self.there.insert(session);
        self.names.insert(start.conversation.to_owned(), session);
        self.kept.insert(session, start.id);
        self.conversations
            .entry(start.id)
            .or_default()
            .push(words(prompt));

        // A process that goes on with a conversation is told from one that begins it.
        let starts = match start.resume {
            true => "resume",
            false => "start",
        };

        self.calls.push(format!(
            "{starts} {session} [{}] {}{prompt}",
            start.title,
            system.map_or_else(String::new, |system| format!("({system}) "))
        ));
        session
    }
}

impl Stage {
    /// What was asked since the last time.
    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.scene.lock().expect("the scene").calls)
    }

    /// The agent `session` ends on its own.
    fn crash(&self, session: u32) {
        self.scene.lock().expect("the scene").there.remove(&session);
        self.ends.notify_waiters();
    }

    /// The agent `session` ends its turn, and flow is not told.
    fn rest(&self, session: u32) {
        self.scene
            .lock()
            .expect("the scene")
            .at_rest
            .insert(session);
    }

    /// Only the agents `sessions` cannot be stopped.
    fn hold(&self, sessions: &[u32]) {
        self.scene.lock().expect("the scene").stubborn = sessions.iter().copied().collect();
    }

    /// The next start does not begin the agent.
    fn fail_next(&self, why: &str) {
        self.fail_with(RunnerError::Start(why.to_owned()));
    }

    /// A start after those that fail already fails with `error`.
    fn fail_with(&self, error: RunnerError) {
        self.scene.lock().expect("the scene").fails.push(error);
    }

    /// The processes that run.
    fn there(&self) -> Vec<u32> {
        let scene = self.scene.lock().expect("the scene");

        scene.there.iter().copied().collect()
    }

    /// The id of the conversation of each start, and whether it went on with it.
    fn ids(&self) -> Vec<(Uuid, bool)> {
        self.scene.lock().expect("the scene").ids.clone()
    }

    /// The agent of the conversation `id` adds `events` to it.
    fn say(&self, id: Uuid, events: impl IntoIterator<Item = ConversationEvent>) {
        let mut scene = self.scene.lock().expect("the scene");

        scene.conversations.entry(id).or_default().extend(events);
    }
}

/// Words that an agent got from flow, as its program keeps them.
fn words(text: &str) -> ConversationEvent {
    ConversationEvent::Words {
        text: Piece {
            text: text.to_owned(),
            left_out: 0,
        },
        by: By::Flow,
    }
}

impl Runner for Stage {
    type Session = u32;

    async fn make_worktree(&self, repo: &str, name: &str) -> Result<PathBuf, RunnerError> {
        let mut scene = self.scene.lock().expect("the scene");
        let made = scene.worktree.clone();

        scene.calls.push(format!("make {repo} {name}"));
        made.ok_or_else(|| RunnerError::NoAnswer("no such repository".to_owned()))
    }

    async fn remove_worktree(&self, worktree: &Path) -> Result<(), RunnerError> {
        let mut scene = self.scene.lock().expect("the scene");

        assert_eq!(Some(worktree), scene.worktree.as_deref());
        scene.calls.push("remove".to_owned());

        match scene.is_dirty {
            true => Err(RunnerError::NoAnswer("?? x".to_owned())),
            false => Ok(()),
        }
    }

    async fn start(&self, start: Start<'_>) -> Result<u32, RunnerError> {
        for path in [start.worktree, start.prompt] {
            assert!(path.is_absolute(), "{}", path.display());
        }

        let prompt = fs::read_to_string(start.prompt).expect("the prompt");

        // As Orca, which would else start an agent that waits for ever.
        if prompt.trim().is_empty() {
            return Err(RunnerError::Start("the prompt has no text".to_owned()));
        }

        let system = start
            .system
            .expect("a system prompt, with the points at least");
        let system = fs::read_to_string(system).expect("the system");
        // Every agent reads the kinds of points of its workflow, after the files of its own.
        let (own, points) = system
            .split_once("# The points of your report")
            .expect("the points");

        assert!(
            points.contains("- `finding`: Something to fix."),
            "{points}"
        );

        let system = Some(own.trim_end()).filter(|own| !own.is_empty());
        let (is_slow, early) = {
            let mut scene = self.scene.lock().expect("the scene");
            let is_early = std::mem::take(&mut scene.is_early);

            (
                scene.is_slow,
                is_early.then(|| scene.count(&start, &prompt, system)),
            )
        };

        if is_slow {
            self.begins.notify_one();
            self.goes_on.notified().await;
        }

        let mut scene = self.scene.lock().expect("the scene");

        if !scene.fails.is_empty() {
            return Err(scene.fails.remove(0));
        }

        Ok(early.unwrap_or_else(|| scene.count(&start, &prompt, system)))
    }

    async fn find(&self, worktree: &Path, conversation: &str) -> Result<Option<u32>, RunnerError> {
        let mut scene = self.scene.lock().expect("the scene");

        assert!(worktree.is_absolute(), "{}", worktree.display());

        if std::mem::take(&mut scene.find_fails) {
            return Err(RunnerError::NoAnswer("it cannot tell".to_owned()));
        }

        // As the runner says: a worktree that is gone has no agent.
        if !worktree.exists() {
            return Ok(None);
        }

        let session = scene.names.get(conversation).copied();

        Ok(session.filter(|session| scene.there.contains(session)))
    }

    async fn send(&self, session: &u32, text: &str) -> Result<(), RunnerError> {
        let is_slow = {
            let mut scene = self.scene.lock().expect("the scene");

            if !scene.there.contains(session) {
                return Err(RunnerError::NoAnswer("it has ended".to_owned()));
            }

            scene.at_rest.remove(session);
            scene.calls.push(format!("send {session} {text}"));

            // As the program of the agent keeps what it gets.
            let id = scene.kept[session];

            scene.conversations.entry(id).or_default().push(words(text));

            if let Some(error) = scene.send_fails.take() {
                return Err(error);
            }

            scene.is_slow
        };

        self.sends.notify_one();

        if is_slow {
            self.goes_on.notified().await;
        }

        Ok(())
    }

    async fn is_running(&self, session: &u32) -> Result<bool, RunnerError> {
        let mut scene = self.scene.lock().expect("the scene");

        if std::mem::take(&mut scene.running_fails) {
            return Err(RunnerError::NoAnswer("it cannot tell".to_owned()));
        }

        Ok(scene.there.contains(session))
    }

    async fn is_at_rest(&self, session: &u32) -> Result<bool, RunnerError> {
        let is_slow = self.scene.lock().expect("the scene").is_slow;

        if is_slow {
            self.begins.notify_one();
            self.goes_on.notified().await;
        }

        let mut scene = self.scene.lock().expect("the scene");

        if std::mem::take(&mut scene.is_unsure) {
            return Err(RunnerError::NoAnswer("it is busy".to_owned()));
        }

        let is_late = scene.late_until.is_some_and(|until| Instant::now() < until);

        Ok(!is_late && scene.at_rest.contains(session))
    }

    async fn ended(&self, session: &u32) -> Result<(), RunnerError> {
        if std::mem::take(&mut self.scene.lock().expect("the scene").wait_fails) {
            return Err(RunnerError::NoAnswer("it is busy".to_owned()));
        }

        loop {
            // Before the look, so that no end comes between the two.
            let ends = self.ends.notified();

            if !self.is_running(session).await? {
                return Ok(());
            }

            ends.await;
        }
    }

    async fn stop(&self, session: &u32) -> Result<(), RunnerError> {
        let mut scene = self.scene.lock().expect("the scene");

        if scene.stubborn.contains(session) {
            return Err(RunnerError::NoAnswer("it holds on".to_owned()));
        }

        scene.there.remove(session);
        self.ends.notify_waiters();
        scene.calls.push(format!("stop {session}"));
        Ok(())
    }

    async fn read(
        &self,
        worktree: &Path,
        id: Uuid,
        reading: Reading,
    ) -> Result<ConversationPart, RunnerError> {
        let mut scene = self.scene.lock().expect("the scene");

        scene.reads.push(worktree.to_owned());

        let said = scene.conversations.get(&id).map_or(&[][..], Vec::as_slice);
        let len = said.len();
        let place = |place| usize::try_from(place).ok().filter(|&place| place <= len);
        let range = match reading {
            Reading::From(from) => place(from).map(|start| start..len.min(start + PART)),
            Reading::Before(before) => place(before).map(|end| end.saturating_sub(PART)..end),
            Reading::Last => Some(len.saturating_sub(PART)..len),
        };

        assert!(worktree.is_absolute(), "{}", worktree.display());

        let Some(range) = range else {
            return Err(RunnerError::Refused {
                code: "no_such_place".to_owned(),
                message: format!("{reading:?} is no place of {id}"),
            });
        };

        let (first, next) = (range.start as u64, range.end as u64);
        let entries = (first..).zip(&said[range]);

        Ok(ConversationPart {
            entries: entries
                .map(|(place, what)| ConversationEntry {
                    place,
                    at: None,
                    what: what.clone(),
                })
                .collect(),
            first,
            next,
            more: next < len as u64,
        })
    }
}

/// The folders of a test: the workflow, a worktree and the run.
struct Place(TempDir);

impl Place {
    fn new() -> Self {
        let place = Self(tempfile::tempdir().expect("a folder"));
        let (workflow, worktree) = (place.path("workflow"), place.path("worktree"));

        fs::create_dir(&workflow).expect("a folder");
        fs::create_dir(&worktree).expect("a folder");

        for (file, text) in [
            ("workflow.toml", WORKFLOW),
            ("rules.md", "Be brief."),
            ("write.md", "Write {{run.brief}} on {{run.branch}}."),
            (
                "mend.md",
                "Mend {{size(previous.points('finding'))}}{{run.stateless ? ' anew' : ''}}.",
            ),
            ("read.md", "Read."),
        ] {
            fs::write(workflow.join(file), text).expect("it writes");
        }

        git(&worktree, &["init", "--quiet", "--initial-branch=issue-12"]);
        commit(&worktree);
        place
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn opening(&self) -> Opening {
        Opening {
            workflow: "workflow".to_owned(),
            repo: "4thlabs/flow".to_owned(),
            subject: "#12".parse().expect("a subject"),
            title: None,
            brief: "#12".parse().expect("a brief"),
            worktree: Some(self.path("worktree")),
            language: "French".to_owned(),
        }
    }

    async fn start(&self, stage: &Stage) -> Result<Run<Stage>, RunError> {
        let opening = self.opening();

        let run = Run::create(
            stage.clone(),
            self.0.path(),
            self.path("run"),
            opening,
            Vec::new(),
        )
        .await;
        let mut run = run?;

        run.launch().await?;
        Ok(run)
    }

    async fn reopen(&self, stage: &Stage) -> Run<Stage> {
        let run = Run::open(stage.clone(), self.0.path(), self.path("run")).await;

        run.unwrap_or_else(|error| panic!("{error}"))
    }

    fn report(&self, task: &str, outcome: Outcome, points: Vec<Point>) -> Report {
        Report {
            task: task.to_owned(),
            outcome,
            head: git(&self.path("worktree"), &["rev-parse", "HEAD"]),
            summary: "It is so.".to_owned(),
            points,
        }
    }
}

fn git(folder: &Path, args: &[&str]) -> String {
    let mut git = Command::new("git");

    // Set in a hook, they would send the commits of the tests to its repository.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        git.env_remove(name);
    }

    let output = git.arg("-C").arg(folder).args(args).output();
    let output = output.expect("git runs");

    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout)
        .expect("UTF-8")
        .trim()
        .to_owned()
}

fn commit(worktree: &Path) {
    let name = ["-c", "user.name=x", "-c", "user.email=x@example.com"];
    let commit = ["commit", "--quiet", "--allow-empty", "--message=x"];

    git(worktree, &[name.as_slice(), &commit].concat());
}

fn finding() -> Point {
    Point::new("finding", [("text", Said::from("x")), ("id", "F1".into())])
}

fn question() -> Point {
    let options = Said::Texts(vec!["a".to_owned(), "b".to_owned()]);

    Point::new(
        "question",
        [("text", "Which one?".into()), ("options", options)],
    )
}

/// Gives the report of the task `task`, and lets the run act on it.
async fn give(
    run: &mut Run<Stage>,
    place: &Place,
    task: &str,
    outcome: Outcome,
    points: Vec<Point>,
) {
    let report = place.report(task, outcome, points);

    let name = conversation(run);

    run.report(&name, report)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(run.turns().end(&name), "{name} has reported");
    sendable(run.advance())
        .await
        .unwrap_or_else(|error| panic!("{error}"));
}

/// The conversation that has the task.
fn conversation(run: &Run<Stage>) -> String {
    run.conversation().expect("an agent").to_owned()
}

/// A run goes on in a task of tokio, which takes only a future that is `Send`.
fn sendable<F: Future + Send>(future: F) -> F {
    future
}

fn paused(why: &str) -> Status {
    Status::Paused {
        why: why.to_owned(),
    }
}

#[tokio::test]
async fn a_run_goes_to_its_end() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    assert_eq!(
        stage.calls(),
        ["start 1 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12."]
    );
    assert_eq!((run.state(), run.status()), ("Write", &Status::Working));

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    assert_eq!(stage.calls(), ["start 2 [4thlabs/flow #12 read] Read."]);

    // The reader is stopped, and the writer goes on in its conversation.
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    assert_eq!(stage.calls(), ["stop 2", "send 1 Mend 1."]);

    give(&mut run, &place, "mend", Outcome::Done, vec![]).await;
    assert_eq!(stage.calls(), ["start 3 [4thlabs/flow #12 read] Read."]);

    give(&mut run, &place, "read", Outcome::NothingToDo, vec![]).await;
    assert_eq!(stage.calls(), ["stop 3", "stop 1"]);
    assert_eq!((run.state(), run.status()), ("End", &Status::Ended));
    assert_eq!(run.entries().len(), 4);

    run.say("x").await.expect_err("it has ended");
    run.restart().await.expect_err("it has ended");
    run.stop().await.expect_err("it has ended");
}

// The made-up runner keeps a conversation as Claude does, for the tests that follow one.
#[tokio::test]
async fn the_stage_keeps_the_conversation_of_an_agent() {
    let (place, stage) = (Place::new(), Stage::default());
    let _run = place.start(&stage).await.expect("it starts");
    let (id, worktree) = (stage.ids()[0].0, place.path("worktree"));
    let text = |text: &str| ConversationEvent::Text {
        text: Piece {
            text: text.to_owned(),
            left_out: 0,
        },
    };

    stage.say(id, [text("a"), text("b"), ConversationEvent::End]);
    stage.send(&1, "Go on.").await.expect("it is sent");

    let first = stage
        .read(&worktree, id, Reading::From(0))
        .await
        .expect("a part");
    let places: Vec<u64> = first.entries.iter().map(|entry| entry.place).collect();

    assert_eq!((places, first.next, first.more), (vec![0, 1, 2], 3, true));
    assert_eq!(first.entries[0].what, words("Write #12 on issue-12."));

    let rest = stage
        .read(&worktree, id, Reading::From(first.next))
        .await
        .expect("a part");
    let what: Vec<_> = rest.entries.into_iter().map(|entry| entry.what).collect();

    assert_eq!(what, [ConversationEvent::End, words("Go on.")]);
    assert_eq!((rest.next, rest.more), (5, false));

    let error = stage
        .read(&worktree, id, Reading::From(6))
        .await
        .expect_err("no place");

    assert!(matches!(error, RunnerError::Refused { code, .. } if code == "no_such_place"));
}

// Its prompt gives only what is new, as the agent knows the rest.
#[tokio::test]
async fn a_kept_agent_that_ended_goes_on_in_its_conversation() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    stage.calls();
    stage.crash(1);

    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    assert_eq!(
        stage.calls(),
        [
            "stop 2",
            "resume 3 [4thlabs/flow #12 mend] (Be brief.) Mend 1."
        ]
    );
    assert_eq!((run.state(), run.status()), ("Mend", &Status::Working));
    assert_eq!(run.conversation(), Some("3-mend"));

    let ids = stage.ids();

    assert_eq!(ids[2], (ids[0].0, true));
}

/// Removes the ids of the conversations from the file of the run, as flow kept it before it gave them.
fn forget_conversations(place: &Place) {
    let file = place.path("run").join("run.json");
    let text = fs::read_to_string(&file).expect("it is there");
    let mut kept: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let kept_as_it_is = kept.as_object_mut().expect("an object");

    assert!(kept_as_it_is.remove("conversations").is_some());
    fs::write(&file, kept.to_string()).expect("it writes");
}

// Its prompt tells the agent when it knows nothing of the run.
#[tokio::test]
async fn an_agent_that_lost_its_conversation_starts_a_new_one() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    drop(run);
    forget_conversations(&place);

    let mut run = place.reopen(&stage).await;

    stage.calls();
    stage.crash(1);

    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    assert_eq!(
        stage.calls(),
        [
            "stop 2",
            "start 3 [4thlabs/flow #12 mend] (Be brief.) Mend 1 anew."
        ]
    );
    assert_eq!((run.state(), run.status()), ("Mend", &Status::Working));

    let ids = stage.ids();

    assert!(!ids[2].1);
    assert_ne!(ids[2].0, ids[0].0);
}

/// What a report from another conversation than the one that has the run is told.
const NOT_ITS_TASK: &str = "the run is not at the task of this conversation";

#[tokio::test]
async fn a_report_from_a_conversation_that_has_not_the_run_is_refused() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let report = place.report("write", Outcome::Done, vec![]);

    let error = run
        .report("9-nobody", report)
        .await
        .expect_err("not its run");

    assert!(error.to_string().contains(NOT_ITS_TASK), "{error}");
    assert!(run.entries().is_empty());
    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    assert_eq!(run.state(), "Read");
}

#[tokio::test]
async fn a_wrong_report_is_refused_and_given_again() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let report = place.report("write", Outcome::Done, vec![]);

    // The agent committed after it wrote its report.
    commit(&place.path("worktree"));

    let error = run
        .report(&conversation(&run), report)
        .await
        .expect_err("an old head");

    assert!(matches!(error, RunError::Report(_)), "{error}");
    run.advance().await.expect("there is nothing to do");
    assert_eq!((run.state(), run.entries().len()), ("Write", 0));

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    assert_eq!(run.state(), "Read");
}

/// A rule of the workflow with no value: the workflow is wrong, not the report. No guard acts on a report that the
/// workflow has not checked, so it is not kept, and the run waits for the maintainer.
#[tokio::test]
async fn a_check_with_no_value_pauses_the_run() {
    let (place, stage) = (Place::new(), Stage::default());
    let file = place.path("workflow").join("workflow.toml");
    // A follow-up has no `id`, which a finding has.
    let check = "\n[points.follow_up.check]\n\"an id\" = \"point.id != ''\"\n";

    fs::write(&file, format!("{WORKFLOW}{check}")).expect("it writes");

    let mut run = place.start(&stage).await.expect("it starts");
    let point = Point::new("follow_up", [("text", Said::from("x"))]);
    let report = place.report("write", Outcome::Done, vec![point]);
    let error = run
        .report(&conversation(&run), report)
        .await
        .expect_err("no value");

    assert!(matches!(error, RunError::NotNow(_)), "{error}");
    assert!(
        error.to_string().ends_with("send no other report"),
        "{error}"
    );
    assert!(
        matches!(run.status(), Status::Paused { .. }),
        "{:?}",
        run.status()
    );
    assert_eq!((run.state(), run.entries().len()), ("Write", 0));

    // The maintainer mends the workflow, which flow reads as it starts, then starts the task again.
    fs::write(&file, WORKFLOW).expect("it writes");
    drop(run);

    let mut run = place.reopen(&stage).await;

    run.restart().await.expect("it goes on");
    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    assert_eq!(run.state(), "Read");
}

#[tokio::test]
async fn one_report_is_taken_for_a_task() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let report = place.report("write", Outcome::Done, vec![]);

    run.report(&conversation(&run), report.clone())
        .await
        .expect("it is right");

    let error = run
        .report(&conversation(&run), report)
        .await
        .expect_err("the second one");

    assert_eq!(
        error.to_string(),
        "the run is at work: no task waits for a report"
    );
}

/// flow gives the id of a new point, keeps the report with it, and says it.
#[tokio::test]
async fn the_journal_keeps_the_ids_that_flow_gave() {
    let (place, stage) = (Place::new(), Stage::default());
    let file = place.path("workflow").join("workflow.toml");
    let with_id = WORKFLOW.replace("id = \"text: Its name.\"", "id = \"id: Its name.\"");

    assert_ne!(with_id, WORKFLOW);
    fs::write(&file, with_id).expect("it writes");

    let mut run = place.start(&stage).await.expect("it starts");
    let finding = Point::new("finding", [("text", Said::from("x"))]);
    let seen = Point::new("follow_up", [("text", Said::from("x"))]);
    let report = place.report("write", Outcome::Done, vec![seen, finding]);
    let given = run
        .report(&conversation(&run), report)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    let given: Vec<(usize, &str)> = given
        .iter()
        .map(|given| (given.point, given.id.as_str()))
        .collect();

    assert_eq!(given, [(1, "F1")]);

    let What::Report { report, .. } = &run.entries()[0].what else {
        panic!("a report");
    };

    assert_eq!(report.points[1].text("id"), Some("F1"));
}

#[tokio::test]
async fn the_maintainer_answers_and_speaks() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    stage.calls();
    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsDecision,
        vec![question()],
    )
    .await;
    assert_eq!((run.state(), run.status()), ("Write", &Status::Asking));

    run.say("a").await.expect("it is an answer");
    run.say("And be quick.").await.expect("it is a message");

    assert_eq!(stage.calls(), ["send 1 a", "send 1 And be quick."]);
    assert_eq!(run.status(), &Status::Working);
    assert!(
        matches!(&run.entries()[1].what, What::Answer { answers, words } if answers == "writer" && words == "a")
    );
    assert!(matches!(&run.entries()[2].what, What::Message { to, .. } if to == "writer"));

    // A new process of its agent reads them, in its conversation.
    stage.crash(1);
    run.say("x").await.expect("it goes on");
    assert_eq!(
        stage.calls(),
        ["resume 2 [4thlabs/flow #12 write] (Be brief.) x"]
    );
    assert_eq!(run.entries().len(), 4);
}

#[tokio::test]
async fn the_words_of_the_maintainer_go_on_with_a_conversation_that_ended() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    // In a paused run.
    stage.calls();
    stage.crash(1);
    run.look().await.expect("it looks");
    assert_eq!(
        run.status(),
        &paused("the agent of write ended with no report")
    );
    run.say("Go on.").await.expect("it goes on");
    assert_eq!(
        stage.calls(),
        ["resume 2 [4thlabs/flow #12 write] (Be brief.) Go on."]
    );
    assert_eq!(run.status(), &Status::Working);
    assert_eq!(run.conversation(), Some("1-write-2"));
    assert!(
        matches!(&run.entries()[0].what, What::Message { to, words } if to == "writer" && words == "Go on.")
    );

    // In a run that asks.
    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsDecision,
        vec![question()],
    )
    .await;
    stage.crash(2);
    run.say("a").await.expect("it is an answer");
    assert_eq!(
        stage.calls(),
        ["resume 3 [4thlabs/flow #12 write] (Be brief.) a"]
    );
    assert_eq!(run.status(), &Status::Working);
    assert!(
        matches!(&run.entries()[2].what, What::Answer { answers, words } if answers == "writer" && words == "a")
    );

    let ids = stage.ids();

    assert_eq!(ids[1..], [(ids[0].0, true), (ids[0].0, true)]);

    // Its task did not reach it: an agent unknown to flow may be there.
    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    stage.crash(3);
    stage.fail_with(RunnerError::NoAnswer("no".to_owned()));
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    assert!(matches!(run.status(), Status::Paused { .. }));
    assert_eq!(run.conversation(), None);

    let error = run.say("Go on.").await.expect_err("nobody has the task");

    assert!(error.to_string().contains("no agent is there"), "{error}");
}

/// The id of the conversation that `run.json` keeps for the writer.
fn kept_conversation(place: &Place) -> serde_json::Value {
    let file = place.path("run").join("run.json");
    let kept: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).expect("it is there")).expect("JSON");

    kept["conversations"]["writer"].clone()
}

/// Whether `entry` says that the conversation of the writer was lost, as the agent did not start.
fn is_lost(entry: &flow_core::journal::Entry, why: &str) -> bool {
    let lost = format!("the agent did not start: {why}");

    entry.from == "writer" && matches!(&entry.what, What::Lost { why } if *why == lost)
}

// Its prompt tells the agent that it knows nothing of the run, and then what waited for it.
#[tokio::test]
async fn a_conversation_that_cannot_be_taken_on_again_starts_anew() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    // For its next task.
    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    stage.calls();
    stage.crash(1);
    stage.fail_next("no such conversation");
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    assert_eq!(
        stage.calls(),
        [
            "stop 2",
            "start 3 [4thlabs/flow #12 mend] (Be brief.) Mend 1 anew."
        ]
    );
    assert_eq!((run.state(), run.status()), ("Mend", &Status::Working));
    assert_eq!(run.conversation(), Some("3-mend-2"));

    let entries = run.entries();

    assert_eq!(entries.len(), 3);
    assert!(is_lost(&entries[2], "no such conversation"), "{entries:?}");

    let ids = stage.ids();

    assert_eq!(ids.len(), 3);
    assert!(!ids[2].1);
    assert_ne!(ids[2].0, ids[0].0);
    assert_eq!(kept_conversation(&place), ids[2].0.to_string());

    // For the maintainer's words, which come after it.
    stage.crash(3);
    run.look().await.expect("it looks");
    stage.fail_next("gone");
    run.say("Go on.").await.expect("it goes on");
    assert_eq!(
        stage.calls(),
        ["start 4 [4thlabs/flow #12 mend] (Be brief.) Mend 1 anew.\n\nGo on."]
    );
    assert_eq!(run.status(), &Status::Working);

    let entries = run.entries();

    assert_eq!(entries.len(), 5);
    assert!(is_lost(&entries[3], "gone"), "{entries:?}");
    assert!(
        matches!(&entries[4].what, What::Message { to, words } if to == "writer" && words == "Go on.")
    );

    let ids = stage.ids();

    assert!(!ids[3].1);
    assert_ne!(ids[3].0, ids[2].0);
    assert_eq!(kept_conversation(&place), ids[3].0.to_string());
}

/// A new process would have no first prompt, and its runner would take its conversation for lost.
#[tokio::test]
async fn words_with_nothing_but_blanks_are_refused() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    stage.calls();
    stage.crash(1);
    run.look().await.expect("it looks");

    let id = stage.ids()[0].0;

    for words in ["", "  \n"] {
        let error = run.say(words).await.expect_err("they say nothing");

        assert!(error.to_string().contains("nothing but blanks"), "{error}");
    }

    assert_eq!(stage.calls(), Vec::<String>::new());
    assert!(run.entries().is_empty());
    assert_eq!(kept_conversation(&place), id.to_string());

    run.say("Go on.").await.expect("it goes on");
    assert_eq!(
        stage.calls(),
        ["resume 2 [4thlabs/flow #12 write] (Be brief.) Go on."]
    );
    assert_eq!(stage.ids()[1], (id, true));
}

/// Has the next start of `future` begin its process, then cuts it there, as a stop of flow would.
async fn cut<F: Future>(stage: &Stage, future: F) {
    {
        let mut scene = stage.scene.lock().expect("the scene");

        scene.is_slow = true;
        scene.is_early = true;
    }

    tokio::select! {
        _ = future => panic!("the start waits"),
        () = stage.begins.notified() => {}
    }

    stage.scene.lock().expect("the scene").is_slow = false;
}

/// flow stops while the maintainer's words start a process of the conversation: a restart stops that process before it
/// goes on with the conversation, and no two run on it.
#[tokio::test]
async fn a_process_that_a_cut_resume_left_is_stopped_before_the_next() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    stage.crash(1);
    run.look().await.expect("it looks");
    stage.calls();
    cut(&stage, run.say("Go on.")).await;
    drop(run);
    assert_eq!(
        stage.calls(),
        ["resume 2 [4thlabs/flow #12 write] (Be brief.) Go on."]
    );

    let mut run = place.reopen(&stage).await;

    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        [
            "stop 2",
            "resume 3 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12."
        ]
    );
    assert_eq!(stage.there(), [3]);
}

/// The same for the first start of a task, in a new conversation: no two agents work in the worktree.
#[tokio::test]
async fn a_process_that_a_cut_start_left_is_stopped_before_the_next() {
    let (place, stage) = (Place::new(), Stage::default());
    let opening = place.opening();
    let made = Run::create(
        stage.clone(),
        place.0.path(),
        place.path("run"),
        opening,
        Vec::new(),
    )
    .await;
    let mut run = made.unwrap_or_else(|error| panic!("{error}"));

    cut(&stage, run.launch()).await;
    drop(run);
    assert_eq!(
        stage.calls(),
        ["start 1 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12."]
    );

    let mut run = place.reopen(&stage).await;

    assert_eq!(
        run.status(),
        &paused("flow stopped while the task started: its agent may be there, unknown to flow")
    );
    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        [
            "stop 1",
            "start 2 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12."
        ]
    );
    assert_eq!(stage.there(), [2]);
}

/// A stop of the run stops the process that a cut start left, though flow never had it.
#[tokio::test]
async fn a_stop_stops_the_process_that_a_cut_start_left() {
    let (place, stage) = (Place::new(), Stage::default());
    let opening = place.opening();
    let made = Run::create(
        stage.clone(),
        place.0.path(),
        place.path("run"),
        opening,
        Vec::new(),
    )
    .await;
    let mut run = made.unwrap_or_else(|error| panic!("{error}"));

    cut(&stage, run.launch()).await;
    drop(run);
    stage.calls();

    let mut run = place.reopen(&stage).await;

    run.stop().await.expect("it stops");
    assert_eq!(stage.calls(), ["stop 1"]);
    assert_eq!(stage.there(), Vec::<u32>::new());
    assert_eq!(run.status(), &Status::Stopped);
}

/// The worktree of a run whose start was cut is removed: the run is stopped all the same.
#[tokio::test]
async fn a_run_whose_cut_start_lost_its_worktree_is_stopped() {
    let (place, stage) = (Place::new(), Stage::default());
    let opening = place.opening();
    let made = Run::create(
        stage.clone(),
        place.0.path(),
        place.path("run"),
        opening,
        Vec::new(),
    )
    .await;
    let mut run = made.unwrap_or_else(|error| panic!("{error}"));

    cut(&stage, run.launch()).await;
    drop(run);
    stage.calls();
    fs::remove_dir_all(place.path("worktree")).expect("it is removed");

    let mut run = place.reopen(&stage).await;

    run.stop().await.expect("it stops");
    assert_eq!(stage.calls(), Vec::<String>::new());
    assert_eq!(run.status(), &Status::Stopped);
}

/// A start that gives no answer, while its process lives on: the restart stops it first.
#[tokio::test]
async fn a_process_that_a_start_with_no_answer_left_is_stopped_before_the_next() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    stage.crash(1);
    stage.calls();
    stage.scene.lock().expect("the scene").is_early = true;
    stage.fail_with(RunnerError::NoAnswer("no answer".to_owned()));
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    assert_eq!(
        stage.calls(),
        [
            "stop 2",
            "resume 3 [4thlabs/flow #12 mend] (Be brief.) Mend 1."
        ]
    );
    assert_eq!(run.status(), &paused("no answer"));

    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        [
            "stop 3",
            "stop 1",
            "resume 4 [4thlabs/flow #12 mend] (Be brief.) Mend 1."
        ]
    );
    assert_eq!(stage.there(), [4]);
}

/// The runner cannot say whether a cut start left a process: nothing starts, and the run waits for the next restart.
#[tokio::test]
async fn a_start_waits_until_the_runner_says_what_a_cut_start_left() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    stage.crash(1);
    run.look().await.expect("it looks");
    cut(&stage, run.say("Go on.")).await;
    drop(run);
    stage.calls();

    let mut run = place.reopen(&stage).await;
    let status = run.status().clone();

    stage.scene.lock().expect("the scene").find_fails = true;

    let error = run.restart().await.expect_err("the runner cannot tell");

    assert!(error.to_string().contains("it cannot tell"), "{error}");
    assert_eq!(stage.calls(), Vec::<String>::new());
    assert_eq!(run.status(), &status);

    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        [
            "stop 2",
            "resume 3 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12."
        ]
    );
    assert_eq!(stage.there(), [3]);
}

/// The new conversation does not start either: the run is paused, and the next try goes on with the old one.
#[tokio::test]
async fn a_new_conversation_that_does_not_start_keeps_the_old_one() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    stage.calls();
    stage.crash(1);
    stage.fail_next("no such conversation");
    stage.fail_next("Do you trust?");
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    assert_eq!(stage.calls(), ["stop 2"]);
    assert_eq!(
        (run.state(), run.status()),
        ("Mend", &paused("the agent did not start: Do you trust?"))
    );
    assert_eq!(run.entries().len(), 2);

    let first = stage.ids()[0].0;

    assert_eq!(kept_conversation(&place), first.to_string());

    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        [
            "stop 1",
            "resume 3 [4thlabs/flow #12 mend] (Be brief.) Mend 1."
        ]
    );
    assert_eq!(stage.ids()[2], (first, true));
}

/// The agent may have started: no new conversation begins beside it.
#[tokio::test]
async fn a_resume_with_no_answer_starts_no_new_conversation() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    stage.calls();
    stage.crash(1);
    stage.fail_with(RunnerError::NoAnswer("no answer".to_owned()));
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    assert_eq!(stage.calls(), ["stop 2"]);
    assert_eq!((run.state(), run.status()), ("Mend", &paused("no answer")));
    assert_eq!(run.entries().len(), 2);
    assert_eq!(stage.ids().len(), 2);
    assert_eq!(kept_conversation(&place), stage.ids()[0].0.to_string());
}

/// The agent may have started all the same: the words are not given again, and no second one goes on with its
/// conversation, until a restart.
#[tokio::test]
async fn the_words_of_the_maintainer_that_start_no_agent_are_not_given_again() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    stage.calls();
    stage.crash(1);
    run.look().await.expect("it looks");
    stage.fail_with(RunnerError::NoAnswer("no answer".to_owned()));

    let error = run.say("Go on.").await.expect_err("it did not start");

    assert_eq!(error.to_string(), "no answer");
    assert_eq!(run.status(), &paused("no answer"));
    assert!(run.entries().is_empty());

    let file = place.path("run").join("run.json");
    let kept: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).expect("it is there")).expect("JSON");

    assert_eq!(kept["given"], false);

    let error = run.say("Go on.").await.expect_err("nobody has the task");

    assert!(error.to_string().contains("no agent is there"), "{error}");

    // So after a stop of flow.
    drop(run);

    let mut run = place.reopen(&stage).await;

    run.say("Go on.").await.expect_err("nobody has the task");
    assert_eq!(stage.calls(), Vec::<String>::new());

    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        ["resume 2 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12."]
    );
}

#[tokio::test]
async fn an_agent_that_ends_pauses_the_run() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    run.look().await.expect("it looks");
    assert_eq!(run.status(), &Status::Working);

    stage.calls();
    stage.crash(1);
    run.look().await.expect("it looks");
    assert_eq!(
        run.status(),
        &paused("the agent of write ended with no report")
    );

    // It goes on in its conversation.
    run.restart().await.expect("it restarts");
    assert_eq!(run.status(), &Status::Working);
    assert_eq!(
        stage.calls(),
        ["resume 2 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12."]
    );
    run.restart().await.expect_err("it is at work");
}

#[tokio::test]
async fn an_agent_that_ended_in_its_task_goes_on_with_it() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    stage.calls();
    stage.crash(1);
    run.look().await.expect("it looks");
    assert_eq!(
        run.status(),
        &paused("the agent of mend ended with no report")
    );

    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        ["resume 3 [4thlabs/flow #12 mend] (Be brief.) Mend 1."]
    );

    let ids = stage.ids();

    assert_eq!(ids[2], (ids[0].0, true));
}

#[tokio::test]
async fn a_run_opened_again_goes_on_in_the_same_conversation() {
    let (place, stage) = (Place::new(), Stage::default());
    let run = place.start(&stage).await.expect("it starts");

    // flow stops, and its agent is still there: it is stopped before another one goes on with the conversation.
    drop(run);

    let mut run = place.reopen(&stage).await;
    let name = conversation(&run);

    let cut = Turn::Cut {
        why: "x".to_owned(),
    };

    run.look().await.expect("it looks");
    run.turn_ended(&name, cut).await.expect("it is taken");
    assert!(matches!(run.status(), Status::Paused { .. }));
    stage.calls();
    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        [
            "stop 1",
            "resume 2 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12."
        ]
    );

    // flow stops, and its agent ends meanwhile.
    drop(run);
    stage.crash(2);

    let mut run = place.reopen(&stage).await;

    run.look().await.expect("it looks");
    assert_eq!(
        run.status(),
        &paused("the agent of write ended with no report")
    );
    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        ["resume 3 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12."]
    );

    let ids = stage.ids();

    assert_eq!(ids[1..], [(ids[0].0, true), (ids[0].0, true)]);
}

#[tokio::test]
async fn a_task_that_failed_pauses_the_run() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    stage.calls();
    give(&mut run, &place, "write", Outcome::Failed, vec![]).await;
    assert_eq!(run.status(), &paused("It is so."));

    // Its agent is still there: the new one has a new conversation all the same.
    run.restart().await.expect("it restarts");
    assert_eq!(stage.calls()[0], "stop 1");
    assert_eq!((run.state(), run.status()), ("Write", &Status::Working));
}

#[tokio::test]
async fn an_agent_that_does_not_start_pauses_the_run() {
    let (place, stage) = (Place::new(), Stage::default());

    stage.fail_next("Do you trust?");

    let mut run = place.start(&stage).await.expect("the run is there");

    assert_eq!(
        run.status(),
        &paused("the agent did not start: Do you trust?")
    );

    run.restart().await.expect("it restarts");
    assert_eq!(run.status(), &Status::Working);
}

#[tokio::test]
async fn a_run_goes_on_after_flow_stopped() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    run.report(
        &conversation(&run),
        place.report("write", Outcome::Done, vec![]),
    )
    .await
    .expect("it is right");
    // flow stops before it acts on the report.
    drop(run);
    stage.calls();

    let mut run = place.reopen(&stage).await;

    run.look().await.expect("it looks");
    assert_eq!((run.state(), run.status()), ("Write", &Status::Working));

    run.advance().await.expect("it goes on");
    assert_eq!(stage.calls(), ["start 2 [4thlabs/flow #12 read] Read."]);
    drop(run);

    // The writer is still known, and gets the next task.
    let mut run = place.reopen(&stage).await;

    run.advance().await.expect("there is nothing to do");
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    assert_eq!(stage.calls(), ["stop 2", "send 1 Mend 1."]);
}

#[tokio::test]
async fn the_maintainer_stops_a_run() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    stage.calls();

    let name = conversation(&run);

    run.stop().await.expect("it stops");

    assert_eq!(stage.calls(), ["stop 2", "stop 1"]);
    assert_eq!(run.status(), &Status::Stopped);
    run.report(&name, place.report("read", Outcome::Done, vec![]))
        .await
        .expect_err("it is stopped");
}

#[tokio::test]
async fn a_stopped_run_does_not_come_back() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let report = place.report("write", Outcome::Done, vec![]);

    run.report(&conversation(&run), report)
        .await
        .expect("it is right");
    run.stop().await.expect("it stops");
    stage.calls();
    run.advance().await.expect("there is nothing to do");

    assert!(stage.calls().is_empty());
    assert_eq!((run.state(), run.status()), ("Write", &Status::Stopped));
}

#[tokio::test]
async fn a_stop_tries_every_agent() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    stage.calls();
    stage.hold(&[2]);

    let error = run.stop().await.expect_err("the reader holds on");

    assert_eq!(error.to_string(), "reader cannot be stopped: it holds on");
    assert_eq!(stage.calls(), ["stop 1"]);
    assert_eq!(run.status(), &paused(&error.to_string()));

    stage.hold(&[]);
    run.stop().await.expect("it stops");
    assert_eq!(stage.calls(), ["stop 2"]);
    assert_eq!(run.status(), &Status::Stopped);
}

#[tokio::test]
async fn a_run_waits_for_its_agents_to_stop() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    stage.calls();
    stage.hold(&[2]);
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;

    let why = paused("reader cannot be stopped: it holds on");

    assert_eq!((run.state(), run.status()), ("Read", &why));
    assert!(stage.calls().is_empty());

    // It goes on from the report, and the writer keeps its conversation.
    stage.hold(&[]);
    run.restart().await.expect("it goes on");
    assert_eq!(stage.calls(), ["stop 2", "send 1 Mend 1."]);

    // The same at the end: the run has not ended while an agent is there.
    give(&mut run, &place, "mend", Outcome::Done, vec![]).await;
    stage.hold(&[1]);
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!(
        (run.state(), run.status()),
        ("Read", &paused("writer cannot be stopped: it holds on"))
    );

    stage.hold(&[]);
    run.restart().await.expect("it goes on");
    assert_eq!((run.state(), run.status()), ("End", &Status::Ended));
}

#[tokio::test]
async fn an_agent_that_asked_may_report() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsDecision,
        vec![question()],
    )
    .await;
    // flow stopped after it sent the answer, and before it kept it.
    give(&mut run, &place, "write", Outcome::Done, vec![]).await;

    assert_eq!((run.state(), run.status()), ("Read", &Status::Working));
}

#[tokio::test]
async fn each_conversation_is_kept_with_its_id() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let file = place.path("run").join("run.json");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    drop(run);

    let ids = stage.ids();
    let text = fs::read_to_string(&file).expect("it is there");
    let kept: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let id = |agent: &str| kept["conversations"][agent].as_str().map(str::to_owned);

    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0].0, ids[1].0);
    assert!(ids.iter().all(|(_, resume)| !resume), "{ids:?}");
    assert_eq!(id("writer"), Some(ids[0].0.to_string()));
    // The reader does not keep its conversation.
    assert_eq!(id("reader"), None);

    forget_conversations(&place);

    let run = place.reopen(&stage).await;

    assert_eq!((run.state(), run.status()), ("Read", &Status::Working));
}

#[tokio::test]
async fn a_stateless_agent_has_a_new_conversation_at_each_task() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
    give(&mut run, &place, "mend", Outcome::Done, vec![]).await;

    // The second reader ends in its task: its run is paused, as nothing goes on with it.
    stage.calls();
    stage.crash(3);
    run.look().await.expect("it looks");
    assert_eq!(
        run.status(),
        &paused("the agent of read ended with no report")
    );
    run.say("Go on.").await.expect_err("nobody has the task");
    run.restart().await.expect("it restarts");
    assert_eq!(stage.calls(), ["start 4 [4thlabs/flow #12 read] Read."]);

    let ids = stage.ids();
    let readers: BTreeSet<Uuid> = [ids[1], ids[2], ids[3]].iter().map(|(id, _)| *id).collect();

    assert_eq!(readers.len(), 3, "{ids:?}");
    assert!(ids.iter().all(|(_, resume)| !resume), "{ids:?}");
}

#[tokio::test]
async fn an_answer_that_was_kept_is_not_asked_again() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let file = place.path("run").join("run.json");

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsDecision,
        vec![question()],
    )
    .await;

    let asking = fs::read(&file).expect("it is there");

    run.say("a").await.expect("it is an answer");
    drop(run);
    // As when flow stops after the journal has the answer.
    fs::write(&file, asking).expect("it writes");

    let run = place.reopen(&stage).await;

    assert_eq!((run.state(), run.status()), ("Write", &Status::Working));
}

#[tokio::test]
async fn a_guard_with_no_value_is_tried_again_on_the_same_report() {
    let (place, stage) = (Place::new(), Stage::default());
    let file = place.path("workflow").join("workflow.toml");
    let next = r#"next = [{ id = "W", to = "Read" }]"#;
    let wrong = r#"next = [{ id = "V", if = "report.points[0].kind == 'x'", to = "End" }, { id = "W", to = "Read" }]"#;

    assert!(WORKFLOW.contains(next));
    fs::write(&file, WORKFLOW.replace(next, wrong)).expect("it writes");

    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    assert!(
        matches!(run.status(), Status::Paused { .. }),
        "{:?}",
        run.status()
    );
    assert_eq!(run.state(), "Write");
    drop(run);
    stage.calls();

    // The maintainer mends the workflow.
    fs::write(&file, WORKFLOW).expect("it writes");

    let mut run = place.reopen(&stage).await;

    run.restart().await.expect("it goes on");
    assert_eq!(stage.calls(), ["start 2 [4thlabs/flow #12 read] Read."]);
}

#[tokio::test]
async fn a_relative_folder_is_made_absolute() {
    let (place, stage) = (Place::new(), Stage::default());
    let here = std::env::current_dir().expect("the folder of the tests");
    let up: std::path::PathBuf = here.components().skip(1).map(|_| "..").collect();
    let relative = |name: &str| {
        let path = place.path(name);

        up.join(path.strip_prefix("/").expect("it is absolute"))
    };
    let opening = Opening {
        workflow: "workflow".to_owned(),
        repo: "4thlabs/flow".to_owned(),
        subject: "#12".parse().expect("a subject"),
        title: None,
        brief: "#12".parse().expect("a brief"),
        worktree: Some(relative("worktree")),
        language: "French".to_owned(),
    };
    let run = Run::create(
        stage.clone(),
        place.0.path(),
        relative("run"),
        opening,
        Vec::new(),
    )
    .await;

    let mut run = run.expect("it is made");

    // The runner checks the paths that it gets.
    run.launch().await.expect("it starts");
    assert_eq!(run.status(), &Status::Working);
}

#[tokio::test]
async fn runs_are_named_found_again_and_watched() {
    let (place, stage) = (Place::new(), Stage::default());
    let (workflows, folder) = (place.0.path(), place.path("runs"));
    let opening = |subject: &str| Opening {
        subject: subject.parse().expect("a subject"),
        title: None,
        ..place.opening()
    };
    let open = async || {
        let opened = Runs::open(stage.clone(), workflows, &folder, nobody(), 9).await;

        opened.expect("the folder")
    };
    let (runs, _) = open().await;

    // The `#` of an issue leaves no `--` in the name.
    assert_eq!(
        start(&runs, opening("#12")).await.expect("it starts"),
        "flow-12"
    );

    let error = start(&runs, opening("13")).await.expect_err("one worktree");

    assert_eq!(
        error.to_string(),
        "the run flow-12 is in this worktree already"
    );

    let link = place.path("link");

    std::os::unix::fs::symlink(place.path("worktree"), &link).expect("a link");

    let linked = Opening {
        worktree: Some(link),
        ..opening("13")
    };

    start(&runs, linked).await.expect_err("the same by a link");

    // The same subject again, once the first run is over.
    runs.run("flow-12")
        .await
        .expect("it is there")
        .stop()
        .await
        .expect("it stops");
    assert_eq!(
        start(&runs, opening("12")).await.expect("it starts"),
        "flow-12-2"
    );

    // Nothing is left of a run that cannot start.
    runs.run("flow-12-2")
        .await
        .expect("it is there")
        .stop()
        .await
        .expect("it stops");

    let wrong = Opening {
        workflow: "../workflow".to_owned(),
        ..opening("14")
    };
    let error = start(&runs, wrong).await.expect_err("a path");

    assert_eq!(error.to_string(), "\"../workflow\" names no workflow");
    assert!(!folder.join("flow-14").exists());

    // flow stops, and an agent ends meanwhile. What is no run is not looked at, and a run that is over may be broken: one
    // whose state is gone is not, as it needs its workflow only to go on.
    assert_eq!(
        start(&runs, opening("15")).await.expect("it starts"),
        "flow-15"
    );
    drop(runs);
    fs::write(folder.join("notes.txt"), "x").expect("it writes");

    let over = folder.join("flow-12/run.json");
    let text = fs::read_to_string(&over).expect("it is there");

    fs::write(&over, text.replace("Write", "Gone")).expect("it writes");
    fs::write(folder.join("flow-12-2/run.json"), r#"{"status":"stopped"}"#).expect("it writes");
    stage.crash(3);

    let (runs, left_out) = open().await;

    assert_eq!(runs.names(), ["flow-12", "flow-15"]);
    assert_eq!(left_out[0].0, "flow-12-2");
    is_paused(&runs, "flow-15").await;

    // One that is not over may have an agent: flow does not go on without it.
    drop(runs);
    fs::remove_dir_all(folder.join("flow-12")).expect("it is there");
    fs::write(place.path("workflow").join("workflow.toml"), "").expect("it writes");

    let error = Runs::open(stage.clone(), workflows, &folder, nobody(), 9).await;
    let error = error.expect_err("a run that is paused").to_string();

    assert!(
        error.contains("the run flow-15 cannot be opened"),
        "{error}"
    );
}

/// Takes the news, which no one reads.
fn nobody() -> UnboundedSender<News> {
    unbounded_channel().0
}

/// Puts a run in the queue, and starts it. Gives its name.
async fn start(runs: &Runs<Stage>, opening: Opening) -> Result<String, RunError> {
    let (name, held) = runs.queue(opening).await?;

    drop(held);
    runs.launch().await;
    Ok(name)
}

/// Waits until the run `name` has no agent at work, and checks that it tells why.
async fn is_paused(runs: &Runs<Stage>, name: &str) {
    let mut at_work = runs.run(name).await.expect("it is there").at_work();

    at_work
        .wait_for(Option::is_none)
        .await
        .expect("it is there");
    assert_eq!(
        runs.run(name).await.expect("it is there").status(),
        &paused("the agent of write ended with no report")
    );
}

#[tokio::test]
async fn a_run_sees_its_agent_end() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = Runs::open(
        stage.clone(),
        place.0.path(),
        &place.path("runs"),
        nobody(),
        9,
    )
    .await;
    let (runs, _) = runs.expect("the folder");
    let name = start(&runs, place.opening()).await.expect("it starts");

    stage.crash(1);
    is_paused(&runs, &name).await;

    // The next one is seen too.
    runs.run(&name)
        .await
        .expect("it is there")
        .restart()
        .await
        .expect("it restarts");
    stage.crash(2);
    is_paused(&runs, &name).await;
}

/// The changes told since the last time.
fn told(changes: &mut Receiver<Change>) -> Vec<Change> {
    let mut told = Vec::new();

    loop {
        match changes.try_recv() {
            Ok(change) => told.push(change),
            Err(TryRecvError::Empty) => return told,
            Err(error) => panic!("{error}"),
        }
    }
}

/// Whether `told` tells only that the run `name` changed, at least once.
fn is_only(told: &[Change], name: &str) -> bool {
    let of_run = Change::Run {
        name: name.to_owned(),
    };

    !told.is_empty() && told.iter().all(|change| *change == of_run)
}

#[tokio::test]
async fn the_runs_tell_each_change() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let mut changes = runs.changes();
    let (name, held) = runs.queue(place.opening()).await.expect("it is queued");
    let of_run = Change::Run { name: name.clone() };

    assert_eq!(told(&mut changes), std::slice::from_ref(&of_run));

    drop(held);
    runs.launch().await;
    assert!(is_only(&told(&mut changes), &name));

    let mut run = runs.run(&name).await.expect("it is there");
    let writer = conversation(&run);
    let report = place.report("write", Outcome::Done, vec![]);

    run.report(&writer, report).await.expect("it is taken");
    assert!(is_only(&told(&mut changes), &name), "a report");

    assert!(run.turns().end(&writer), "it has reported");
    run.advance().await.expect("it goes on");
    assert_eq!(run.state(), "Read");
    assert!(is_only(&told(&mut changes), &name), "a state");

    run.say("x").await.expect("it is said");
    assert!(is_only(&told(&mut changes), &name), "words");

    run.stop().await.expect("it stops");
    assert!(is_only(&told(&mut changes), &name), "a status");

    drop(run);
    runs.clean(&name)
        .await
        .expect("it is there")
        .expect("it is cleaned");
    assert!(runs.run(&name).await.is_none());
    assert_eq!(told(&mut changes).last(), Some(&of_run), "a run cleaned");

    runs.set_parallel(Some(3)).await.expect("it is kept");
    assert_eq!(told(&mut changes), [Change::Parallel]);
}

/// The value of `key` in the `run.json` of `place`, which `change` changes. The run must be dropped.
fn kept(
    place: &Place,
    key: &str,
    change: impl FnOnce(&mut serde_json::Value),
) -> serde_json::Value {
    let file = place.path("run").join("run.json");
    let text = fs::read_to_string(&file).expect("it is there");
    let mut kept: serde_json::Value = serde_json::from_str(&text).expect("JSON");

    change(&mut kept);
    fs::write(&file, kept.to_string()).expect("it writes");
    kept[key].clone()
}

#[tokio::test]
async fn a_run_tells_since_when_it_is_in_its_status() {
    let (place, stage) = (Place::new(), Stage::default());
    let run = place.start(&stage).await.expect("it starts");
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);

    drop(run);
    kept(&place, "since", |kept| {
        kept["since"] = serde_json::to_value(long_ago).expect("JSON");
    });

    // It is kept, and stays while the status does.
    let mut run = place.reopen(&stage).await;

    assert_eq!((run.status(), run.since()), (&Status::Working, long_ago));
    run.say("x").await.expect("it is said");
    assert_eq!((run.status(), run.since()), (&Status::Working, long_ago));

    run.stop().await.expect("it stops");
    assert!(run.since() > long_ago);

    let stopped = run.since();

    drop(run);
    assert_eq!(place.reopen(&stage).await.since(), stopped);
}

#[tokio::test]
async fn a_run_kept_with_no_moment_takes_it_from_its_journal() {
    let (place, stage) = (Place::new(), Stage::default());
    let run = place.start(&stage).await.expect("it starts");
    let forget = |kept: &mut serde_json::Value| {
        kept.as_object_mut().expect("an object").remove("since");
    };

    // With no entry, it is when it was put in the queue.
    drop(run);

    let queued = kept(&place, "queued", forget);
    let queued: SystemTime = serde_json::from_value(queued).expect("a moment");
    let mut run = place.reopen(&stage).await;

    assert_eq!(run.since(), queued);

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    drop(run);
    kept(&place, "since", forget);

    let run = place.reopen(&stage).await;
    let last = run.entries().last().cloned().expect("an entry");

    assert_eq!(Some(flow_core::journal::moment(run.since())), last.at);
}

/// The end of a turn that nothing follows.
fn over() -> Turn {
    Turn::Over {
        words: "All done!".to_owned(),
    }
}

/// What the agent of `run` is told when it ends a turn for good.
async fn stops(run: &mut Run<Stage>) -> Option<String> {
    let name = conversation(run);

    run.turn_ended(&name, over()).await.expect("it is taken")
}

#[tokio::test]
async fn an_agent_that_stops_with_no_report_is_asked_for_it() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let first = conversation(&run);

    for _ in 0..5 {
        let told = run.turn_ended(&first, Turn::Waits).await;

        assert_eq!(told.expect("it is taken"), None);
    }

    for _ in 0..2 {
        let told = stops(&mut run).await.expect("a reminder");

        assert!(told.contains("with \"write\" as its `task`"), "{told}");
    }

    // The maintainer speaks: the agent has something new to do.
    run.say("Go on.").await.expect("it is sent");
    assert!(stops(&mut run).await.is_some());
    assert!(stops(&mut run).await.is_some());
    assert_eq!(stops(&mut run).await, None);
    assert_eq!(
        *run.status(),
        paused("the agent of write stopped with no report. Its last words: All done!")
    );

    // It starts again from zero, and the conversation before it counts no more.
    run.restart().await.expect("it restarts");
    assert_ne!(conversation(&run), first);

    for turn in [
        over(),
        Turn::Cut {
            why: "x".to_owned(),
        },
    ] {
        let told = run.turn_ended(&first, turn).await;

        assert_eq!(told.expect("it is taken"), None);
        assert_eq!(*run.status(), Status::Working);
    }

    assert!(stops(&mut run).await.is_some());
    assert!(stops(&mut run).await.is_some());
}

/// What an agent is sent when it stopped with no report of `write` while flow was not there.
const ASKED: &str = "send 1 You stopped, and flow has no report of what its last message asked you. If it is done, report \
                     it now with `task_report`, with \"write\" as its `task`. Else go on, or report `needs_decision` to \
                     ask the maintainer.";

#[tokio::test]
async fn an_agent_that_stopped_while_flow_was_away_is_asked_for_its_report() {
    let (place, stage) = (Place::new(), Stage::default());

    drop(place.start(&stage).await.expect("it starts"));
    stage.calls();

    // It is at work, twice: the end of its turn will come to flow.
    let mut run = place.reopen(&stage).await;

    run.look().await.expect("it looks");
    run.look().await.expect("it looks");
    stage.rest(1);
    run.look().await.expect("it looks");
    assert!(stage.calls().is_empty());
    drop(run);

    // It is at rest. A runner that cannot say is asked again, and the agent is told once.
    let mut run = place.reopen(&stage).await;

    stage.scene.lock().expect("the scene").is_unsure = true;
    run.look().await.expect_err("the runner cannot say");
    assert!(stage.calls().is_empty());
    run.look().await.expect("it looks");
    assert_eq!(stage.calls(), [ASKED]);
    stage.rest(1);
    run.look().await.expect("it looks");
    assert!(stage.calls().is_empty());

    // It counts among the reminders.
    assert!(stops(&mut run).await.is_some());
    assert_eq!(stops(&mut run).await, None);
    assert!(matches!(run.status(), Status::Paused { .. }));
}

#[tokio::test]
async fn an_agent_that_waits_for_a_command_is_never_paused_for_it() {
    let (place, stage) = (Place::new(), Stage::default());

    drop(place.start(&stage).await.expect("it starts"));
    stage.calls();

    for _ in 0..5 {
        let mut run = place.reopen(&stage).await;

        stage.rest(1);
        run.look().await.expect("it looks");
        assert_eq!(stage.calls(), [ASKED]);

        let name = conversation(&run);
        let told = run.turn_ended(&name, Turn::Waits).await;

        assert_eq!(told.expect("it is taken"), None);
        assert_eq!(*run.status(), Status::Working);
    }
}

#[tokio::test]
async fn an_agent_that_owes_no_report_is_not_asked_for_it() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let look = async || {
        let mut run = place.reopen(&stage).await;

        stage.rest(1);
        run.advance().await.expect("it goes on");
        run.look().await.expect("it looks");
        run
    };

    // It asked.
    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsDecision,
        vec![question()],
    )
    .await;
    drop(run);
    stage.calls();

    let mut run = look().await;

    assert!(stage.calls().is_empty());

    // It just got its answer, and Orca may not have seen it at work yet.
    run.turns().end(&conversation(&run));
    run.say("a").await.expect("it is sent");
    stage.rest(1);
    run.look().await.expect("it looks");
    assert_eq!(stage.calls(), ["send 1 a"]);

    // Its run is paused.
    let cut = Turn::Cut {
        why: "x".to_owned(),
    };
    let name = conversation(&run);

    run.turn_ended(&name, cut).await.expect("it is taken");
    drop(run);

    let mut run = look().await;

    assert_eq!(*run.status(), paused("the agent of write was cut: x"));
    assert!(stage.calls().is_empty());

    // It gave its report, which flow had no time to act on.
    run.report(
        &conversation(&run),
        place.report("write", Outcome::Done, vec![]),
    )
    .await
    .unwrap_or_else(|error| panic!("{error}"));
    drop(run);

    let run = look().await;

    assert_eq!((run.state(), run.status()), ("Read", &Status::Working));
    assert_eq!(stage.calls(), ["start 2 [4thlabs/flow #12 read] Read."]);
}

#[tokio::test]
async fn an_agent_that_asked_is_not_asked_by_a_second_look() {
    let (place, stage) = (Place::new(), Stage::default());

    drop(place.start(&stage).await.expect("it starts"));
    stage.calls();

    let mut run = place.reopen(&stage).await;

    stage.scene.lock().expect("the scene").is_unsure = true;
    run.look().await.expect_err("the runner cannot say");
    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsDecision,
        vec![question()],
    )
    .await;
    stage.rest(1);
    run.look().await.expect("it looks");
    assert_eq!(*run.status(), Status::Asking);
    assert!(stage.calls().is_empty());
}

/// The runs of `place`.
async fn open(place: &Place, stage: &Stage) -> Runs<Stage> {
    let folder = place.path("runs");
    let runs = Runs::open(stage.clone(), place.0.path(), &folder, nobody(), 9).await;

    runs.expect("the folder").0
}

/// flow stops: returns once nothing holds the run `name` any more, so that it can be opened again.
async fn leave(runs: Runs<Stage>, name: &str) {
    let mut at_work = runs.run(name).await.expect("it is there").at_work();

    drop(runs);

    // It fails once the run is dropped.
    while at_work.changed().await.is_ok() {}
}

/// The runs of `place`, with one whose agent stopped while flow was away. A first look at it waits for `goes_on`. Gives
/// the name of the run and of the conversation too.
async fn open_during_a_look(place: &Place, stage: &Stage) -> (Runs<Stage>, String, String) {
    let runs = open(place, stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let writer = conversation(&runs.run(&name).await.expect("it is there"));

    leave(runs, &name).await;
    stage.calls();
    stage.rest(1);
    stage.scene.lock().expect("the scene").is_slow = true;

    let runs = open(place, stage).await;

    stage.begins.notified().await;
    (runs, name, writer)
}

#[tokio::test]
async fn a_turn_that_ends_during_the_look_counts_once() {
    let (place, stage) = (Place::new(), Stage::default());
    let (runs, name, writer) = open_during_a_look(&place, &stage).await;
    let ends = async || {
        let told = runs.turn_ended(&name, &writer, over()).await;

        told.expect("the run").expect("it is taken")
    };

    // The end of the turn waits for the look, which tells the agent.
    let (told, ()) = tokio::join!(biased; ends(), async {
        stage.goes_on.notify_one();
        stage.sends.notified().await;
        stage.goes_on.notify_one();
    });

    assert_eq!(told, None);
    assert_eq!(stage.calls(), [ASKED]);

    // The next ones count.
    assert!(ends().await.is_some());
    assert_eq!(ends().await, None);
    assert!(matches!(
        runs.run(&name).await.expect("it is there").status(),
        Status::Paused { .. }
    ));
}

#[tokio::test]
async fn a_turn_cut_during_the_look_pauses_the_run() {
    // Before the agent is asked, then once it has the message, and the runner has not returned yet.
    for is_asked in [false, true] {
        let (place, stage) = (Place::new(), Stage::default());
        let (runs, name, writer) = open_during_a_look(&place, &stage).await;
        let ask = async || {
            stage.goes_on.notify_one();
            stage.sends.notified().await;
        };

        if is_asked {
            ask().await;
        }

        let cut = Turn::Cut {
            why: "rate_limit".to_owned(),
        };
        let (told, ()) = tokio::join!(biased; runs.turn_ended(&name, &writer, cut), async {
            if !is_asked {
                ask().await;
            }

            stage.goes_on.notify_one();
        });

        assert_eq!(told.expect("the run").expect("it is taken"), None);
        assert_eq!(
            runs.run(&name).await.expect("it is there").status(),
            &paused("the agent of write was cut: rate_limit"),
            "asked: {is_asked}"
        );
    }
}

#[tokio::test]
async fn the_runs_ask_the_agents_that_stopped_while_flow_was_away() {
    for (is_unsure, is_late, wait_fails) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        // The second look must not come at once.
        (false, true, true),
    ] {
        let (place, stage) = (Place::new(), Stage::default());
        let runs = open(&place, &stage).await;
        let name = start(&runs, place.opening()).await.expect("it starts");

        leave(runs, &name).await;
        stage.calls();
        stage.rest(1);
        // The clock goes to the next look at once, when there is nothing else to do.
        tokio::time::pause();

        {
            let mut scene = stage.scene.lock().expect("the scene");

            scene.is_unsure = is_unsure;
            scene.late_until = is_late.then(|| Instant::now() + Duration::from_secs(2));
            scene.wait_fails = wait_fails;
        }

        let _runs = open(&place, &stage).await;
        let asked = tokio::time::timeout(Duration::from_secs(3600), stage.sends.notified());

        asked.await.unwrap_or_else(|_| {
            panic!("unsure: {is_unsure}, late: {is_late}, failed wait: {wait_fails}")
        });
        assert_eq!(stage.calls(), [ASKED]);
        tokio::time::resume();
    }
}

#[tokio::test]
async fn a_paused_run_goes_on_with_its_agent() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let cut = || Turn::Cut {
        why: "rate_limit".to_owned(),
    };
    let name = conversation(&run);

    // The maintainer wakes it.
    run.turn_ended(&name, cut()).await.expect("it is taken");
    assert_eq!(
        *run.status(),
        paused("the agent of write was cut: rate_limit")
    );
    stage.calls();
    run.say("Go on.").await.expect("it is sent");
    assert_eq!(*run.status(), Status::Working);
    assert_eq!(stage.calls(), ["send 1 Go on."]);

    // Or a command that it had started does, and it gives its report.
    run.turn_ended(&name, cut()).await.expect("it is taken");
    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    assert_eq!((run.state(), run.status()), ("Read", &Status::Working));

    // flow stops after it took the late report, and before it acted on it.
    let name = conversation(&run);

    run.turn_ended(&name, cut()).await.expect("it is taken");
    run.report(
        &conversation(&run),
        place.report("read", Outcome::Done, vec![finding()]),
    )
    .await
    .unwrap_or_else(|error| panic!("{error}"));
    drop(run);

    let mut run = place.reopen(&stage).await;

    assert!(run.turns().end(&name));
    run.advance().await.expect("it goes on");
    assert_eq!((run.state(), run.status()), ("Mend", &Status::Working));

    // The next one does not start: nobody has the task, though the writer is there.
    stage.fail_next("no");
    give(&mut run, &place, "mend", Outcome::Done, vec![]).await;
    assert!(matches!(run.status(), Status::Paused { .. }));
    assert_eq!(run.conversation(), None);
    run.say("Go on.").await.expect_err("nobody has the task");

    // One that cannot be stopped does not start the run again.
    run.restart().await.expect("it restarts");
    stage.hold(&[3]);

    let name = conversation(&run);

    run.stop().await.expect_err("it holds on");
    run.report(&name, place.report("read", Outcome::Done, vec![]))
        .await
        .expect_err("the maintainer stopped the run");
    stage.hold(&[]);
    run.restart().await.expect("it restarts");

    // One that has ended since the pause cannot be spoken to.
    let name = conversation(&run);

    run.turn_ended(&name, cut()).await.expect("it is taken");
    stage.crash(4);

    let error = run.say("Go on.").await.expect_err("it has ended");

    assert!(error.to_string().contains("its agent has ended"), "{error}");
}

#[tokio::test]
async fn flow_writes_to_an_agent_once_the_turn_of_its_report_is_over() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let (name, turns) = (conversation(&run), run.turns());
    let asks = place.report("write", Outcome::NeedsDecision, vec![question()]);

    run.report(&conversation(&run), asks)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    run.advance().await.expect("it asks");
    stage.calls();

    // The second one is looked at once the first one has gone as far as it can.
    let (said, ()) = tokio::join!(biased; run.say("a"), async {
        assert!(stage.calls().is_empty());
        assert!(turns.end(&name));
    });

    said.expect("it is sent");
    assert_eq!(stage.calls(), ["send 1 a"]);

    // The next turn is one of work.
    assert!(!turns.end(&name));
    assert!(stops(&mut run).await.is_some());

    // After flow stopped, the turn of the last report may still be under way.
    let report = place.report("write", Outcome::Done, vec![]);

    run.report(&conversation(&run), report)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    drop(run);

    let run = place.reopen(&stage).await;

    assert!(run.turns().end(&name));
}

#[tokio::test]
async fn an_agent_with_nothing_to_report_stops_in_peace() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let writer = conversation(&run);

    // It asked.
    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsDecision,
        vec![question()],
    )
    .await;
    assert_eq!(stops(&mut run).await, None);
    assert_eq!(*run.status(), Status::Asking);
    run.say("a").await.expect("it is sent");
    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    assert_eq!(run.state(), "Read");

    // Another agent works now.
    for _ in 0..5 {
        let told = run.turn_ended(&writer, over()).await;

        assert_eq!(told.expect("it is taken"), None);
    }

    assert!(stops(&mut run).await.is_some());

    let reader = conversation(&run);

    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!(
        run.turn_ended(&reader, over()).await.expect("it is taken"),
        None
    );
    assert_eq!(*run.status(), Status::Ended);
}

#[tokio::test]
async fn the_queue_goes_on_when_there_is_a_place() {
    let (place, stage) = (Place::new(), Stage::default());
    let folder = place.path("runs");
    let open = async |parallel| {
        let opened = Runs::open(stage.clone(), place.0.path(), &folder, nobody(), parallel);

        opened.await.expect("the folder").0
    };
    let runs = open(2).await;
    let states = async |runs: &Runs<Stage>| {
        let mut states = Vec::new();

        for name in ["flow-9", "flow-8", "flow-7", "flow-6"] {
            let run = runs.run(name).await.expect("it is there");

            states.push(run.status().to_string());
        }

        states.join(", ")
    };
    let act = async |runs: &Runs<Stage>, name: &str, outcome, points| {
        let mut run = runs.run(name).await.expect("it is there");

        give(&mut run, &place, "write", outcome, points).await;
    };

    stage.scene.lock().expect("the scene").worktree = Some(place.path("worktree"));

    // In the order of their start, not of their names.
    for subject in ["9", "8", "7", "6"] {
        let opening = Opening {
            subject: subject.parse().expect("a subject"),
            title: None,
            worktree: None,
            ..place.opening()
        };
        let (name, run) = runs.queue(opening).await.expect("it is in the queue");

        assert_eq!(
            (name, run.status()),
            (format!("flow-{subject}"), &Status::Queued)
        );
        assert_eq!(run.worktree(), None);
    }

    runs.launch().await;
    assert_eq!(
        states(&runs).await,
        "at work, at work, in the queue, in the queue"
    );

    // Nobody is there to read a word.
    let mut queued = runs.run("flow-7").await.expect("it is there");

    queued.say("x").await.expect_err("it has no agent");
    queued.restart().await.expect_err("it is not paused");
    drop(queued);

    // One that goes on to its next task keeps its place, and one that asks leaves it.
    act(&runs, "flow-9", Outcome::Done, vec![]).await;
    runs.launch().await;
    assert_eq!(
        states(&runs).await,
        "at work, at work, in the queue, in the queue"
    );
    act(&runs, "flow-8", Outcome::NeedsDecision, vec![question()]).await;
    runs.launch().await;
    assert_eq!(
        states(&runs).await,
        "at work, waiting for an answer, at work, in the queue"
    );

    // With its answer it goes on at once, over the number.
    let mut asks = runs.run("flow-8").await.expect("it is there");

    asks.say("a").await.expect("it is sent");
    asks.stop().await.expect("it stops");
    drop(asks);
    runs.launch().await;
    assert_eq!(
        states(&runs).await,
        "at work, stopped, at work, in the queue"
    );

    // The maintainer wants more, also after flow stopped.
    let parallel = runs.set_parallel(Some(3)).await.expect("it is kept");

    assert_eq!((parallel.count, parallel.default), (3, 2));
    drop(runs);

    let runs = open(1).await;

    assert_eq!(
        (runs.parallel().await.count, runs.parallel().await.default),
        (3, 1)
    );
    runs.launch().await;
    assert_eq!(states(&runs).await, "at work, stopped, at work, at work");

    // Back to the settings: no run is stopped.
    assert_eq!(runs.set_parallel(None).await.expect("it is kept").count, 1);
    assert_eq!(runs.set_parallel(None).await.expect("as before").count, 1);
    runs.launch().await;
    assert_eq!(states(&runs).await, "at work, stopped, at work, at work");
    drop(runs);
    assert_eq!(open(1).await.parallel().await.count, 1);
}

#[tokio::test]
async fn the_queue_goes_on_alone() {
    let (place, stage) = (Place::new(), Stage::default());
    let folder = place.path("runs");
    let (tell, mut news) = unbounded_channel();
    let runs = Runs::open(stage.clone(), place.0.path(), &folder, tell, 0).await;
    let runs = Arc::new(runs.expect("the folder").0);
    let queue = Arc::clone(&runs);
    let serves = tokio::spawn(async move { queue.serve().await });

    for subject in ["1", "2", "3"] {
        let opening = Opening {
            subject: subject.parse().expect("a subject"),
            title: None,
            worktree: None,
            ..place.opening()
        };

        runs.queue(opening).await.expect("it is in the queue");
    }

    // What keeps the first one from its start would keep the others too: it has its place until the maintainer stops it.
    runs.set_parallel(Some(1)).await.expect("it is kept");

    for name in ["flow-1", "flow-2"] {
        let last = news.recv().await.expect("a pause");

        assert_eq!(
            (last.run.as_str(), last.status),
            (name, paused("no such repository"))
        );
        runs.launch().await;

        let next = runs.run("flow-3").await.expect("it is there");

        assert_eq!(*next.status(), Status::Queued);
        drop(next);

        let mut run = runs.run(name).await.expect("it is there");

        if name == "flow-1" {
            run.stop().await.expect("it stops");
        }
    }

    // flow stops: no other run starts.
    runs.close().await;
    serves.abort();
}

#[tokio::test]
async fn no_run_leaves_the_queue_once_flow_stops() {
    let (place, stage) = (Place::new(), Stage::default());
    let folder = place.path("runs");
    let runs = Runs::open(stage.clone(), place.0.path(), &folder, nobody(), 2).await;
    let (runs, _) = runs.expect("the folder");

    {
        let mut scene = stage.scene.lock().expect("the scene");

        (scene.worktree, scene.is_slow) = (Some(place.path("worktree")), true);
    }

    for subject in ["1", "2"] {
        let opening = Opening {
            subject: subject.parse().expect("a subject"),
            title: None,
            worktree: None,
            ..place.opening()
        };

        runs.queue(opening).await.expect("it is in the queue");
    }

    // flow stops while the first one starts.
    let stops = async {
        stage.begins.notified().await;

        tokio::join!(biased; runs.close(), async {
            stage.scene.lock().expect("the scene").is_slow = false;
            stage.goes_on.notify_one();
        });
    };

    tokio::join!(runs.launch(), stops);
    assert_eq!(stage.scene.lock().expect("the scene").started, 1);
}

#[tokio::test]
async fn flow_makes_the_worktree_and_removes_it_once_cleaned() {
    let (place, stage) = (Place::new(), Stage::default());
    let opening = Opening {
        worktree: None,
        ..place.opening()
    };
    let folder = place.path("runs");
    let runs = Runs::open(stage.clone(), place.0.path(), &folder, nobody(), 9).await;
    let (runs, _) = runs.expect("the folder");

    // It is not made: the run is there, and tries again.
    let name = start(&runs, opening).await.expect("it is there");
    let mut run = runs.run(&name).await.expect("it is there");

    assert_eq!(*run.status(), paused("no such repository"));
    assert_eq!(run.worktree(), None);
    stage.scene.lock().expect("the scene").worktree = Some(place.path("worktree"));
    run.restart().await.expect("it restarts");
    assert_eq!(run.worktree(), Some(place.path("worktree").as_path()));
    assert_eq!(
        stage.calls(),
        [
            "make 4thlabs/flow flow-12",
            "make 4thlabs/flow flow-12",
            "start 1 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12.",
        ]
    );
    drop(run);

    // It stays once the run ended: no other run can have it.
    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!(*run.status(), Status::Ended);
    assert_eq!(run.worktree(), Some(place.path("worktree").as_path()));
    assert!(!stage.calls().contains(&"remove".to_owned()));
    drop(run);

    let error = start(&runs, place.opening())
        .await
        .expect_err("it is taken");

    assert!(
        error.to_string().contains("in this worktree already"),
        "{error}"
    );

    // One with changes in no commit stays, and the run with it.
    stage.scene.lock().expect("the scene").is_dirty = true;

    let cleaned = runs.clean(&name).await.expect("it is there");
    let error = cleaned.expect_err("it holds changes");

    assert!(error.to_string().contains("stays"), "{error}");
    assert_eq!(runs.names(), std::slice::from_ref(&name));

    // Once they are in a commit, the maintainer cleans it again.
    stage.scene.lock().expect("the scene").is_dirty = false;
    stage.calls();

    let cleaned = runs.clean(&name).await.expect("it is there");

    assert_eq!(
        cleaned.expect("it is cleaned"),
        place.path("runs/cleaned/flow-12")
    );
    assert_eq!(stage.calls(), ["remove"]);
    assert!(runs.names().is_empty());
}

#[tokio::test]
async fn a_run_is_cleaned_once_the_maintainer_is_done_with_it() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");

    // Not while it is at work.
    let cleaned = runs.clean(&name).await.expect("it is there");
    let error = cleaned.expect_err("it is at work");

    assert!(error.to_string().contains("stop it first"), "{error}");

    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    drop(run);

    // It waits for the maintainer, also after flow stopped, until they clean it.
    leave(runs, &name).await;

    let runs = open(&place, &stage).await;
    let waiting = runs.waiting().await;

    assert_eq!(waiting.len(), 1);

    let news = waiting[0].to_string();
    let worktree = place.path("worktree");

    assert!(
        news.contains(&format!("Its worktree: {}", worktree.display())),
        "{news}"
    );
    assert!(news.contains("`runs_clean`"), "{news}");
    stage.calls();
    runs.clean(&name)
        .await
        .expect("it is there")
        .expect("it is cleaned");

    // A worktree of the maintainer is not removed. The run leaves every list, and its journal is put away.
    assert_eq!(stage.calls(), Vec::<String>::new());
    assert!(worktree.exists());
    assert!(runs.waiting().await.is_empty());
    assert!(runs.names().is_empty());
    assert!(runs.restart(&name, Some("Read"), None).await.is_none());
    assert!(!place.path("runs/flow-12").exists());
    assert!(place.path("runs/cleaned/flow-12/journal.jsonl").exists());
    drop(runs);

    // Nor is it found again. A new run of the issue does not have its name, which is the one of its branch, and a stopped
    // run is cleaned too.
    let runs = open(&place, &stage).await;

    assert!(runs.names().is_empty());

    let name = start(&runs, place.opening()).await.expect("it starts");

    assert_eq!(name, "flow-12-2");
    runs.run(&name)
        .await
        .expect("it is there")
        .stop()
        .await
        .expect("it stops");
    runs.clean(&name)
        .await
        .expect("it is there")
        .expect("it is cleaned");
    assert!(place.path("runs/cleaned/flow-12-2/journal.jsonl").exists());
}

/// The names of the earlier runs that a new run keeps for its prompts, as its file holds them.
fn earlier_of(place: &Place, name: &str) -> serde_json::Value {
    let kept = fs::read_to_string(place.path(&format!("runs/{name}/run.json"))).expect("the run");
    let kept: serde_json::Value = serde_json::from_str(&kept).expect("JSON");

    kept["earlier"].clone()
}

/// A run that flow left out at its start is in no list, and `task_journal` would refuse its name: a new run does not
/// name it, and names the others.
#[tokio::test]
async fn a_run_that_flow_left_out_is_no_earlier_run() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;

    for expected in [serde_json::json!([]), serde_json::json!(["flow-12"])] {
        let name = start(&runs, place.opening()).await.expect("it starts");
        let mut run = runs.run(&name).await.expect("it is there");

        give(&mut run, &place, "write", Outcome::Done, vec![]).await;
        give(&mut run, &place, "read", Outcome::Done, vec![]).await;
        drop(run);
        assert_eq!(earlier_of(&place, &name), expected, "{name}");
    }

    leave(runs, "flow-12-2").await;

    // The journal of the first one is wrong, and its file still says its subject: flow leaves it out, as it is over.
    let journal = place.path("runs/flow-12/journal.jsonl");
    let text = fs::read_to_string(&journal).expect("the journal");

    fs::write(&journal, text + "not an entry\n").expect("it writes");

    let folder = place.path("runs");
    let opened = Runs::open(stage.clone(), place.0.path(), &folder, nobody(), 9).await;
    let (runs, left_out) = opened.expect("the folder");
    let left_out: Vec<&str> = left_out.iter().map(|(name, _)| name.as_str()).collect();

    assert_eq!(left_out, ["flow-12"]);

    let name = start(&runs, place.opening()).await.expect("it starts");

    assert_eq!(name, "flow-12-3");
    assert_eq!(earlier_of(&place, &name), serde_json::json!(["flow-12-2"]));
}

#[tokio::test]
async fn the_journal_of_a_run_is_read_under_way_and_once_cleaned() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![finding()]).await;
    drop(run);

    let journal = async || {
        let journal = runs.journal(&name).await;

        journal.expect("it is there").expect("it reads")
    };
    let under_way = journal().await;

    assert_eq!(under_way.len(), 1);
    assert!(under_way[0].at.is_some());

    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "read", Outcome::Done, vec![]).await;

    let whole = run.entries();

    drop(run);
    assert_eq!(journal().await, whole);

    runs.clean(&name)
        .await
        .expect("it is there")
        .expect("it is cleaned");

    // The run is in no list, and its journal is read from `cleaned/`.
    assert!(runs.names().is_empty());
    assert_eq!(journal().await, whole);

    for name in [
        "flow-13",
        "..",
        ".",
        "cleaned",
        "flow-12/",
        "./flow-12",
        "a/b",
        "",
    ] {
        assert!(runs.journal(name).await.is_none(), "{name:?}");
    }
}

/// An agent reads its journal during its turn, while the run may hold its lock until that turn ends: the journal and the
/// view of a run of the list are read without the lock, of a run queued or opened again.
#[tokio::test]
async fn the_journal_of_a_run_is_read_while_the_run_is_held() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![finding()]).await;

    let whole = run.entries();
    // Only so that a read that waits for the lock fails, rather than hangs.
    let unheld = Duration::from_secs(5);
    let detail = run.detail(&name);

    assert_eq!(runs.detail(&name), Some(detail.clone()));
    assert_eq!(runs.views(), [detail.run]);

    let entries = tokio::time::timeout(unheld, runs.entries(&name)).await;

    assert_eq!(
        entries.expect("it does not wait for the lock"),
        Some(whole.clone())
    );

    let journal = tokio::time::timeout(unheld, runs.journal(&name)).await;

    assert_eq!(
        journal
            .expect("it does not wait for the lock")
            .expect("it is there")
            .expect("it reads"),
        whole
    );
    drop(run);
    leave(runs, &name).await;

    let runs = open(&place, &stage).await;
    let mut run = runs.run(&name).await.expect("it is there");
    let entries = tokio::time::timeout(unheld, runs.entries(&name)).await;

    assert_eq!(runs.detail(&name), Some(run.detail(&name)));
    let journal = tokio::time::timeout(unheld, runs.journal(&name)).await;

    assert_eq!(
        entries.expect("it does not wait for the lock"),
        Some(whole.clone())
    );
    assert_eq!(
        journal
            .expect("it does not wait for the lock")
            .expect("it is there")
            .expect("it reads"),
        whole
    );
    assert_eq!(runs.entries("flow-13").await, None);

    run.stop().await.expect("it stops");
    drop(run);
    runs.clean(&name)
        .await
        .expect("it is there")
        .expect("it is cleaned");

    // A run cleaned leaves the list: its agents are gone.
    assert_eq!(runs.entries(&name).await, None);
    assert_eq!(runs.detail(&name), None);
    assert!(runs.views().is_empty());
}

/// A folder of `cleaned/` with the name of a run, left by an older flow or put there by hand, takes no name of a run of
/// the list: the journal of the run cleaned is read by the name that `clean` gives.
#[tokio::test]
async fn a_cleaned_run_never_takes_the_name_of_a_run_in_the_list() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![finding()]).await;
    run.stop().await.expect("it stops");

    let first = run.entries();

    drop(run);

    let second = start(&runs, place.opening()).await.expect("it starts");

    assert_eq!(second, "flow-12-2");
    fs::create_dir_all(place.path("runs/cleaned/flow-12")).expect("a folder of an older flow");

    let put_away = runs
        .clean(&name)
        .await
        .expect("it is there")
        .expect("it is cleaned");
    let cleaned = put_away
        .file_name()
        .and_then(|name| name.to_str())
        .expect("a name");

    assert_ne!(cleaned, second, "{}", put_away.display());
    assert_eq!(
        put_away.parent(),
        Some(place.path("runs/cleaned").as_path())
    );

    let journal = runs.journal(cleaned).await;

    assert_eq!(journal.expect("it is there").expect("it reads"), first);
}

#[tokio::test]
async fn an_ended_run_keeps_its_place_in_the_order_of_the_queue() {
    let (place, stage) = (Place::new(), Stage::default());

    stage.scene.lock().expect("the scene").worktree = Some(place.path("worktree"));

    let folder = place.path("runs");
    let opened = Runs::open(stage.clone(), place.0.path(), &folder, nobody(), 1);
    let (runs, _) = opened.await.expect("the folder");
    let queue = async |subject: &str| {
        let opening = Opening {
            subject: subject.parse().expect("a subject"),
            title: None,
            worktree: None,
            ..place.opening()
        };

        runs.queue(opening).await.expect("it is in the queue").0
    };
    let states = async || {
        let mut states = Vec::new();

        for name in ["flow-9", "flow-8", "flow-7"] {
            if let Some(run) = runs.run(name).await {
                states.push(run.status().to_string());
            }
        }

        states.join(", ")
    };
    let end = async |name: &str| {
        let mut run = runs.run(name).await.expect("it is there");

        give(&mut run, &place, "write", Outcome::Done, vec![]).await;
        give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    };

    queue("9").await;
    queue("8").await;
    runs.launch().await;
    end("flow-9").await;
    runs.launch().await;
    assert_eq!(states().await, "ended, at work");

    // Sent on, it goes before a run put in the queue after it.
    queue("7").await;

    let restarted = runs.restart("flow-9", Some("Read"), None);

    restarted.await.expect("it is there").expect("it goes on");
    runs.launch().await;
    assert_eq!(states().await, "in the queue, at work, in the queue");
    end("flow-8").await;
    runs.launch().await;
    assert_eq!(states().await, "at work, ended, in the queue");
}

#[tokio::test]
async fn the_news_of_a_run_are_told_once() {
    let (place, stage) = (Place::new(), Stage::default());
    let (tell, mut news) = unbounded_channel();
    let folder = place.path("runs");
    let runs = Runs::open(stage.clone(), place.0.path(), &folder, tell, 9).await;
    let (runs, _) = runs.expect("the folder");

    start(&runs, place.opening()).await.expect("it starts");
    assert!(runs.waiting().await.is_empty());

    let asks = async || {
        let mut run = runs.run("flow-12").await.expect("it is there");

        give(
            &mut run,
            &place,
            "write",
            Outcome::NeedsDecision,
            vec![question()],
        )
        .await;
    };

    asks().await;

    let first = news.recv().await.expect("a question");

    assert_eq!(first.status, Status::Asking);
    assert_eq!(runs.waiting().await, std::slice::from_ref(&first));

    let text = first.to_string();

    assert!(
        text.starts_with("flow-12 (4thlabs/flow #12) asks:\n\nWhich one?\n- a\n- b\n"),
        "{text}"
    );
    assert!(text.contains("`runs_say`"), "{text}");

    // A second question is told too, though the run asks as before.
    runs.run("flow-12")
        .await
        .expect("it is there")
        .say("a")
        .await
        .expect("it is sent");
    asks().await;
    assert_eq!(
        news.recv().await.expect("a question").status,
        Status::Asking
    );

    // So is an agent that ends. What the maintainer does is not told.
    stage.crash(1);

    let paused = news.recv().await.expect("a pause").to_string();

    assert!(
        paused.starts_with(
            "flow-12 (4thlabs/flow #12) is paused (the agent of write ended with no report)."
        ),
        "{paused}"
    );

    runs.run("flow-12")
        .await
        .expect("it is there")
        .restart()
        .await
        .expect("it restarts");

    for (task, points) in [("write", vec![]), ("read", vec![])] {
        let mut run = runs.run("flow-12").await.expect("it is there");

        give(&mut run, &place, task, Outcome::Done, points).await;
    }

    let end = news.recv().await.expect("the end");

    assert_eq!(end.status, Status::Ended);
    assert_eq!(runs.waiting().await, [end]);
    news.try_recv().expect_err("nothing more");
}

#[tokio::test]
async fn a_report_waits_for_the_start_of_its_run() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = Runs::open(
        stage.clone(),
        place.0.path(),
        &place.path("runs"),
        nobody(),
        9,
    )
    .await;
    let (runs, _) = runs.expect("the folder");
    let report = async {
        stage.begins.notified().await;
        assert_eq!(runs.names(), ["flow-12"]);
        stage.goes_on.notify_one();

        let mut run = runs.run("flow-12").await.expect("it is there");
        let name = run.conversation().expect("an agent").to_owned();

        run.report(&name, place.report("write", Outcome::Done, vec![]))
            .await
    };

    stage.scene.lock().expect("the scene").is_slow = true;

    let (started, reported) = tokio::join!(start(&runs, place.opening()), report);

    assert_eq!(started.expect("it starts"), "flow-12");
    reported.expect("it is right");
}

#[tokio::test]
async fn each_try_of_a_task_has_its_own_files() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    stage.crash(1);
    run.look().await.expect("it looks");
    run.restart().await.expect("it restarts");

    for file in [
        "scratch/1-write",
        "scratch/1-write-2",
        "prompts/1-write.md",
        "prompts/1-write-2.md",
    ] {
        assert!(place.path("run").join(file).exists(), "{file}");
    }
}

#[tokio::test]
async fn a_run_that_cannot_be_is_refused() {
    let (place, stage) = (Place::new(), Stage::default());
    let run = place.start(&stage).await.expect("it starts");

    drop(run);

    let error = place.start(&stage).await.expect_err("it is there already");

    assert!(error.to_string().ends_with("has a run already"), "{error}");

    let place = Place::new();

    git(
        &place.path("worktree"),
        &["checkout", "--quiet", "--detach"],
    );

    let error = place.start(&stage).await.expect_err("no branch");

    assert!(error.to_string().ends_with("is on no branch"), "{error}");
    assert!(!place.path("run").exists());
}

#[test]
fn every_problem_of_the_files_is_given() {
    let place = Place::new();
    let folder = place.path("workflow");

    fs::write(folder.join("read.md"), "a\n{{nobody}}").expect("it writes");
    fs::remove_file(folder.join("rules.md")).expect("it is there");

    let error = Loaded::open(&folder)
        .expect_err("two wrong files")
        .to_string();
    let lines: Vec<&str> = error.lines().collect();

    assert_eq!(lines.len(), 2, "{error}");
    assert!(
        lines[0].contains("read.md:2: \"nobody\" is not a let"),
        "{error}"
    );
    assert!(lines[1].contains("rules.md: No such file"), "{error}");
}

#[test]
fn the_list_says_what_each_workflow_is_for_or_why_it_is_refused() {
    let place = Place::new();
    let wrong = place.path("wrong");

    fs::create_dir(&wrong).expect("a folder");
    fs::write(wrong.join("workflow.toml"), "first = 1").expect("it writes");

    let listed = list(&place.path("")).expect("the folder is there");
    let names: Vec<&str> = listed.iter().map(|listed| listed.name.as_str()).collect();

    // The other folders of the place hold no workflow.
    assert_eq!(names, ["workflow", "wrong"]);
    assert_eq!(listed[0].description.as_deref(), Some("Writes."));
    assert_eq!(listed[0].refused, None);
    assert_eq!(listed[1].description, None);

    let refused = listed[1].refused.as_deref().unwrap_or_default();

    assert!(refused.contains("workflow.toml:1: "), "{refused}");
}

#[tokio::test]
async fn the_maintainer_sends_a_run_to_a_state() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    stage.calls();

    let error = run.restart_at("Nowhere", "x").await.expect_err("no state");

    assert_eq!(
        error.to_string(),
        "the workflow \"workflow\" has no state \"Nowhere\""
    );

    // The reader at work is stopped, and the writer keeps its conversation.
    run.restart_at("Mend", "Mend the title.")
        .await
        .expect("it goes on");
    assert_eq!(
        stage.calls(),
        [
            "stop 2",
            "send 1 Mend 0.\n\nThe maintainer sent the run to this task: no step of it led here, and what \
             is above is what the run holds so far. They said: Mend the title.\n"
        ]
    );
    assert_eq!((run.state(), run.status()), ("Mend", &Status::Working));

    let last = run.entries().pop().expect("an entry");
    let sent = What::Restart {
        state: "Mend".to_owned(),
        words: "Mend the title.".to_owned(),
    };

    assert_eq!((last.from.as_str(), last.what), ("maintainer", sent));

    // The agent of the task is stopped too, even one that keeps its conversation, which a new process goes on with.
    run.restart_at("Write", "").await.expect("it goes on");
    assert_eq!(
        stage.calls(),
        [
            "stop 1",
            "resume 3 [4thlabs/flow #12 write] (Be brief.) Write #12 on issue-12.\n\nThe maintainer sent the \
             run to this task: no step of it led here, and what is above is what the run holds so far. They said \
             nothing.\n"
        ]
    );

    // Unless its report is in: the run does not act on that report.
    let name = conversation(&run);

    run.report(
        &conversation(&run),
        place.report("write", Outcome::Done, vec![]),
    )
    .await
    .expect("it is right");
    assert!(run.turns().end(&name), "{name} has reported");
    run.restart_at("Mend", "").await.expect("it goes on");
    assert_eq!(
        stage.calls(),
        [
            "send 3 Mend 0.\n\nThe maintainer sent the run to this task: no step of it led here, and what is above \
          is what the run holds so far. They said nothing.\n"
        ]
    );
    run.advance().await.expect("there is nothing to do");
    assert_eq!((run.state(), run.status()), ("Mend", &Status::Working));

    // One that cannot be stopped pauses the run, at its state.
    stage.hold(&[3]);

    let error = run.restart_at("Read", "x").await.expect_err("it holds on");

    assert_eq!(
        (run.state(), run.status()),
        ("Mend", &paused(&error.to_string()))
    );

    stage.hold(&[]);
    run.restart_at("End", "Done by hand.")
        .await
        .expect("it ends");
    assert_eq!(stage.calls(), ["stop 3"]);
    assert_eq!(run.status(), &Status::Ended);

    // An ended run goes back to the queue, in the worktree of the maintainer, which flow never removes.
    run.restart_at("Read", "Read it again.")
        .await
        .expect("it goes on");
    assert_eq!((run.state(), run.status()), ("Read", &Status::Queued));
    run.launch().await.expect("it starts");
    assert_eq!(
        stage.calls(),
        [
            "start 4 [4thlabs/flow #12 read] Read.\n\nThe maintainer sent the run to this task: no step of it led \
             here, and what is above is what the run holds so far. They said: Read it again.\n"
        ]
    );

    run.stop().await.expect("it stops");
    run.restart_at("Read", "x")
        .await
        .expect_err("it is stopped");
}

#[tokio::test]
async fn an_ended_run_goes_on_in_its_worktree() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = Runs::open(
        stage.clone(),
        place.0.path(),
        &place.path("runs"),
        nobody(),
        9,
    )
    .await;
    let (runs, _) = runs.expect("the folder");
    let opening = Opening {
        worktree: None,
        ..place.opening()
    };

    stage.scene.lock().expect("the scene").worktree = Some(place.path("worktree"));

    let name = start(&runs, opening).await.expect("it starts");
    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!(
        (run.status(), run.worktree()),
        (&Status::Ended, Some(place.path("worktree").as_path()))
    );
    drop(run);
    assert!(!stage.calls().contains(&"remove".to_owned()));

    let refused = runs.restart(&name, None, Some("x")).await;
    let error = refused.expect("it is there").expect_err("no state");

    assert!(
        error.to_string().contains("words go with a state"),
        "{error}"
    );
    assert!(runs.restart("flow-99", Some("Read"), None).await.is_none());

    let restarted = runs
        .restart(&name, Some("Read"), Some("Read it again."))
        .await;
    let run = restarted.expect("it is there").expect("it goes on");

    assert_eq!((run.state(), run.status()), ("Read", &Status::Queued));
    drop(run);

    runs.launch().await;
    assert_eq!(
        stage.calls(),
        [
            "start 3 [4thlabs/flow #12 read] Read.\n\nThe maintainer sent the run to this task: no step of it led \
             here, and what is above is what the run holds so far. They said: Read it again.\n"
        ]
    );
    assert_eq!(
        runs.run(&name).await.expect("it is there").status(),
        &Status::Working
    );
}

#[tokio::test]
async fn an_ended_run_does_not_take_back_a_worktree_of_another_run() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = Runs::open(
        stage.clone(),
        place.0.path(),
        &place.path("runs"),
        nobody(),
        9,
    )
    .await;
    let (runs, _) = runs.expect("the folder");
    let name = start(&runs, place.opening()).await.expect("it starts");
    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    drop(run);

    let other = Opening {
        subject: "#13".parse().expect("a subject"),
        title: None,
        ..place.opening()
    };

    start(&runs, other).await.expect("the worktree is free");

    let restarted = runs.restart(&name, Some("Read"), None).await;
    let error = restarted.expect("it is there").expect_err("it is taken");

    assert_eq!(
        error.to_string(),
        "the run flow-13 is in this worktree already"
    );
    assert_eq!(
        runs.run(&name).await.expect("it is there").status(),
        &Status::Ended
    );
}

#[tokio::test]
async fn a_worktree_that_is_gone_is_not_made_again() {
    let (place, stage) = (Place::new(), Stage::default());
    let opening = Opening {
        worktree: None,
        ..place.opening()
    };

    {
        let mut scene = stage.scene.lock().expect("the scene");

        (scene.worktree, scene.is_dirty) = (Some(place.path("worktree")), true);
    }

    let run = Run::create(
        stage.clone(),
        place.0.path(),
        place.path("run"),
        opening,
        Vec::new(),
    )
    .await;
    let mut run = run.expect("it is made");

    run.launch().await.expect("it starts");
    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!(run.status(), &Status::Ended);

    // Removed by hand: flow would make one without its work.
    fs::remove_dir_all(place.path("worktree")).expect("it is removed");

    let error = run.restart_at("Read", "x").await.expect_err("it is gone");

    assert!(error.to_string().contains("start a new run"), "{error}");
    assert_eq!((run.status(), run.worktree()), (&Status::Ended, None));

    // flow forgets it, and does not ask Orca to remove it.
    stage.calls();
    run.clean().await.expect("nothing is left to remove");
    assert_eq!(stage.calls(), Vec::<String>::new());
}

#[tokio::test]
async fn a_run_whose_worktree_is_gone_pauses() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    let report = place.report("write", Outcome::Done, vec![]);

    run.report(&conversation(&run), report)
        .await
        .expect("it is taken");
    fs::remove_dir_all(place.path("worktree")).expect("it is removed");
    run.advance().await.expect("it pauses");

    let Status::Paused { why } = run.status() else {
        panic!("{:?}", run.status());
    };

    assert!(why.ends_with("is gone"), "{why}");
}

#[tokio::test]
async fn a_restart_that_flow_did_not_keep_is_done_at_its_next_start() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    // flow stops after it stopped the reader and wrote the entry, and before it kept the state.
    drop(run);
    stage.crash(2);

    let mut journal = Journal::open(&place.path("run/journal.jsonl")).expect("the journal");
    let sent = What::Restart {
        state: "Mend".to_owned(),
        words: "x".to_owned(),
    };

    journal.push(MAINTAINER, sent).expect("it is written");
    drop(journal);

    let mut run = place.reopen(&stage).await;

    assert_eq!(
        (run.state(), run.status()),
        (
            "Mend",
            &paused("flow stopped while it sent the run to Mend: restart its task")
        )
    );

    stage.calls();
    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        [
            "stop 1",
            "resume 3 [4thlabs/flow #12 mend] (Be brief.) Mend 0.\n\nThe maintainer sent the run to this task: \
             no step of it led here, and what is above is what the run holds so far. They said: x\n"
        ]
    );
    assert_eq!((run.state(), run.status()), ("Mend", &Status::Working));
}

#[tokio::test]
async fn an_ended_run_reads_its_workflow_again() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!(run.status(), &Status::Ended);

    let file = place.path("workflow/workflow.toml");
    let again = "\n[state.Again]\ndo = \"read\"\nnext = [{ id = \"A\", to = \"End\" }]\n";

    fs::write(&file, format!("{WORKFLOW}{again}")).expect("it writes");
    run.restart_at("Again", "x")
        .await
        .expect("the state is there");
    assert_eq!((run.state(), run.status()), ("Again", &Status::Queued));
}

#[tokio::test]
async fn an_ended_run_goes_on_when_its_workflow_lost_its_end() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!((run.state(), run.status()), ("End", &Status::Ended));

    let file = place.path("workflow/workflow.toml");

    fs::write(&file, WORKFLOW.replace("End", "Done")).expect("it writes");

    // flow starts again: the run is there all the same.
    drop(run);

    let mut run = place.reopen(&stage).await;

    assert_eq!((run.state(), run.status()), ("End", &Status::Ended));

    let error = run.restart_at("End", "x").await.expect_err("it is gone");

    assert_eq!(
        error.to_string(),
        "the workflow \"workflow\" has no state \"End\""
    );
    assert_eq!(run.conversation(), None);

    run.restart_at("Read", "x").await.expect("it goes on");
    assert_eq!((run.state(), run.status()), ("Read", &Status::Queued));
}

#[tokio::test]
async fn a_run_sent_to_its_end_ends_at_the_next_start_of_flow() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    // flow stops after it stopped the writer and wrote the entry, and before the run ended.
    drop(run);
    stage.crash(1);

    let mut journal = Journal::open(&place.path("run/journal.jsonl")).expect("the journal");
    let sent = What::Restart {
        state: "End".to_owned(),
        words: "Done by hand.".to_owned(),
    };

    journal.push(MAINTAINER, sent).expect("it is written");
    drop(journal);
    run = place.reopen(&stage).await;

    assert_eq!((run.state(), run.status()), ("End", &Status::Ended));
}

#[tokio::test]
async fn a_stopped_run_keeps_the_worktree_of_flow_until_it_is_cleaned() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let opening = Opening {
        worktree: None,
        ..place.opening()
    };

    stage.scene.lock().expect("the scene").worktree = Some(place.path("worktree"));

    let name = start(&runs, opening).await.expect("it starts");

    runs.run(&name)
        .await
        .expect("it is there")
        .stop()
        .await
        .expect("it stops");

    // Else a clean would remove it under another run.
    let error = start(&runs, place.opening())
        .await
        .expect_err("it is taken");

    assert!(
        error.to_string().contains("in this worktree already"),
        "{error}"
    );
}

#[tokio::test]
async fn a_run_whose_workflow_is_gone_is_there_until_it_is_cleaned() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let opening = Opening {
        worktree: None,
        ..place.opening()
    };

    stage.scene.lock().expect("the scene").worktree = Some(place.path("worktree"));

    let name = start(&runs, opening).await.expect("it starts");
    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    drop(run);
    leave(runs, &name).await;

    // Its workflow is renamed: flow opens the run all the same, as it needs its workflow only to go on.
    fs::rename(place.path("workflow"), place.path("other")).expect("it moves");

    let folder = place.path("runs");
    let opened = Runs::open(stage.clone(), place.0.path(), &folder, nobody(), 9).await;
    let (runs, left_out) = opened.expect("the folder");

    assert!(left_out.is_empty());
    assert_eq!(runs.waiting().await.len(), 1);

    let restarted = runs.restart(&name, Some("Read"), None).await;
    let error = restarted.expect("it is there").expect_err("no workflow");

    assert!(error.to_string().contains("workflow"), "{error}");

    // It keeps its worktree from a run of another workflow.
    let other = Opening {
        workflow: "other".to_owned(),
        subject: "#13".parse().expect("a subject"),
        title: None,
        worktree: Some(place.path("worktree")),
        ..place.opening()
    };
    let error = start(&runs, other).await.expect_err("it is taken");

    assert_eq!(
        error.to_string(),
        "the run flow-12 is in this worktree already"
    );

    // Until the maintainer cleans it.
    stage.calls();

    let cleaned = runs.clean(&name).await.expect("it is there");

    assert_eq!(
        cleaned.expect("it is cleaned"),
        place.path("runs/cleaned/flow-12")
    );
    assert_eq!(stage.calls(), ["remove"]);
    assert!(runs.names().is_empty());
}

#[tokio::test]
async fn a_run_that_flow_cannot_read_is_cleaned_all_the_same() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let opening = Opening {
        worktree: None,
        ..place.opening()
    };

    stage.scene.lock().expect("the scene").worktree = Some(place.path("worktree"));

    let name = start(&runs, opening).await.expect("it starts");
    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    drop(run);
    leave(runs, &name).await;

    // Its file has only what tells that it ended, and where its worktree is.
    let worktree = place.path("worktree");
    let kept = serde_json::json!({"status": "ended", "opening": {}, "worktree": worktree});

    fs::write(place.path("runs/flow-12/run.json"), kept.to_string()).expect("it writes");

    let folder = place.path("runs");
    let opened = Runs::open(stage.clone(), place.0.path(), &folder, nobody(), 9).await;
    let (runs, left_out) = opened.expect("the folder");

    assert_eq!(left_out.len(), 1);
    assert!(runs.names().is_empty());
    stage.calls();

    let cleaned = runs.clean(&name).await.expect("it is known");

    assert_eq!(
        cleaned.expect("it is cleaned"),
        place.path("runs/cleaned/flow-12")
    );
    assert_eq!(stage.calls(), ["remove"]);
    assert!(runs.clean(&name).await.is_none());
    drop(runs);

    let opened = Runs::open(stage.clone(), place.0.path(), &folder, nobody(), 9).await;

    assert!(opened.expect("the folder").1.is_empty());
}

#[test]
fn a_run_written_before_the_brief_reads_its_issue() {
    let stored = r#"{"workflow":"w","repo":"4thlabs/flow","subject":"12","worktree":null,"language":"French"}"#;
    let opening: Opening = serde_json::from_str(stored).expect("it reads");

    assert_eq!(opening.subject.as_str(), "12");
    assert_eq!(opening.brief.as_str(), "#12");

    // Nothing checked its subject then: it opens all the same.
    let long = "x".repeat(50);
    let stored = stored.replace("\"12\"", &format!("{long:?}"));
    let opening: Opening = serde_json::from_str(&stored).expect("it reads");

    assert_eq!(opening.subject.as_str(), long);

    // flow writes it again, with its brief, and reads it as it was.
    let written = serde_json::to_string(&opening).expect("it writes");
    let again: Opening = serde_json::from_str(&written).expect("it reads again");

    assert_eq!(again, opening);
}

#[test]
fn a_run_written_before_titles_opens_with_none_and_keeps_one_it_was_given() {
    let stored = r##"{"workflow":"w","repo":"4thlabs/flow","subject":"#12","brief":"#12","worktree":null,"language":"French"}"##;
    let opening: Opening = serde_json::from_str(stored).expect("it reads");

    assert_eq!(opening.title, None);

    // A run with none writes none, as before titles.
    let written = serde_json::to_value(&opening).expect("it writes");

    assert!(written.get("title").is_none(), "{written}");

    let titled = Opening {
        title: Some("The workflow as a metro map".parse().expect("a title")),
        ..opening
    };
    let written = serde_json::to_string(&titled).expect("it writes");
    let again: Opening = serde_json::from_str(&written).expect("it reads again");

    assert_eq!(again, titled);
}

/// A workflow where the writer may ask `advise`, whose agent keeps its conversation, and `read`, whose agent does not.
const TEAM: &str = r#"
description = "Writes, with advice."
first = "Write"

[agents]
writer = { cli = "claude", model = "opus", effort = "high", stateless = false, system = ["rules.md"] }
reader = { cli = "claude", model = "opus", effort = "high" }
sage   = { cli = "claude", model = "opus", effort = "high", stateless = false }

[tasks]
write  = { prompt = "write.md", agent = "writer", asks = { advise = 1, read = 1 } }
advise = { prompt = "advise.md", agent = "sage" }
read   = { prompt = "read.md", agent = "reader" }

[state.Write]
do = "write"
next = [{ id = "W", to = "Read" }]

[state.Read]
do = "read"
next = [{ id = "R", to = "End" }]

[state.End]

[points.finding]
about = "Something to fix."
keys = { text = "text: What is wrong.", id = "text: Its name." }
"#;

/// What flow adds to the prompt of a task that the writer asks.
const QUESTIONED: &str = "The agent of the task `write` asks you this while it does it";

/// What the writer gets of the answer of `advise`, with no point.
const ADVICE: &str =
    "send 1 The task `advise` answers your question:\n\nIt is so.\n\nGo on with your task.";

fn team() -> Place {
    let place = Place::new();
    let workflow = place.path("workflow");

    fs::write(workflow.join("workflow.toml"), TEAM).expect("it writes");
    fs::write(
        workflow.join("write.md"),
        "Write, with {{size(all.advise)}} advice.",
    )
    .expect("it writes");
    fs::write(workflow.join("advise.md"), "Advise.").expect("it writes");
    place
}

/// A question to the task `to`.
fn asks(to: &str) -> Vec<Point> {
    let mut point = question();

    point.keys.insert("to".to_owned(), to.into());
    vec![point]
}

#[tokio::test]
async fn since_is_the_start_of_the_task_of_the_state() {
    let (place, stage) = (team(), Stage::default());
    let run = place.start(&stage).await.expect("it starts");
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);

    drop(run);
    kept(&place, "since", |kept| {
        kept["since"] = serde_json::to_value(long_ago).expect("JSON");
    });

    // A report that the run does not act on leaves it at the same task.
    let mut run = place.reopen(&stage).await;
    let report = place.report("write", Outcome::Done, vec![]);

    commit(&place.path("worktree"));
    run.report(&conversation(&run), report)
        .await
        .expect_err("an old head");
    run.advance().await.expect("there is nothing to do");
    assert_eq!((run.state(), run.since()), ("Write", long_ago));

    // A task asked starts, and its answer reaches the agent that asked: the task of the state goes on all along.
    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    assert_eq!((run.status(), run.since()), (&Status::Working, long_ago));
    give(&mut run, &place, "advise", Outcome::Done, vec![]).await;
    assert_eq!(stage.calls().last().map(String::as_str), Some(ADVICE));
    assert_eq!((run.status(), run.since()), (&Status::Working, long_ago));

    // The task of the next state starts, with the run at work all along.
    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    assert_eq!((run.state(), run.status()), ("Read", &Status::Working));
    assert!(run.since() > long_ago);
}

#[tokio::test]
async fn an_agent_asks_the_tasks_that_it_may() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    stage.calls();

    // The task asked starts with its prompt, then the question, and the run is at work at its state.
    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;

    let calls = stage.calls();

    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(
        calls[0].starts_with(&format!(
            "start 2 [4thlabs/flow #12 advise] Advise.\n\n{QUESTIONED}"
        )),
        "{calls:?}"
    );
    assert!(calls[0].contains("Which one?"), "{calls:?}");
    assert_eq!((run.state(), run.status()), ("Write", &Status::Working));
    assert_eq!(*run.at_work().borrow(), Some(2));

    // Its report is the answer: the agent that asked gets it, and the one that answered keeps its conversation.
    give(&mut run, &place, "advise", Outcome::Done, vec![]).await;
    assert_eq!(stage.calls(), [ADVICE]);
    assert!(matches!(
        &run.entries()[1].what,
        What::Report { answers: Some(asker), .. } if asker == "writer"
    ));
    assert_eq!((run.state(), run.status()), ("Write", &Status::Working));
    assert_eq!(*run.at_work().borrow(), Some(1));

    // Once in a turn of the task, and only the tasks that it names.
    let again = place.report("write", Outcome::NeedsAnswer, asks("advise"));
    let refused = run
        .report(&conversation(&run), again)
        .await
        .expect_err("it has asked once");

    assert!(
        refused.to_string().contains("has asked advise 1 times"),
        "{refused}"
    );

    let itself = place.report("write", Outcome::NeedsAnswer, asks("write"));
    let refused = run
        .report(&conversation(&run), itself)
        .await
        .expect_err("it may not ask it");

    assert!(
        refused.to_string().contains("it may ask advise, read"),
        "{refused}"
    );

    // One that has a new conversation for each task is stopped after its answer, which gives its points.
    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("read"),
    )
    .await;
    assert!(stage.calls()[0].starts_with(&format!(
        "start 3 [4thlabs/flow #12 read] Read.\n\n{QUESTIONED}"
    )));
    give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;

    let calls = stage.calls();

    assert_eq!(calls[0], "stop 3");
    assert!(
        calls[1].starts_with(
            "send 1 The task `read` answers your question:\n\nIt is so.\n\n[{\"kind\":\"finding\""
        ),
        "{calls:?}"
    );

    // The task of the state goes on: its report is the one that the guards read.
    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    assert_eq!(stage.calls(), ["start 4 [4thlabs/flow #12 read] Read."]);
    assert_eq!(run.state(), "Read");
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!((run.state(), run.status()), ("End", &Status::Ended));
}

/// The agent that asked is still there while the task asked works: a command that it started may wake it.
#[tokio::test]
async fn the_agent_that_asked_does_not_report_for_the_task_asked() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let writer = conversation(&run);

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    stage.calls();

    let entries = run.entries().len();

    for task in ["advise", "write"] {
        let report = place.report(task, Outcome::Done, vec![]);
        let error = run.report(&writer, report).await.expect_err("not its task");

        assert!(error.to_string().contains(NOT_ITS_TASK), "{task}: {error}");
        assert_eq!(run.entries().len(), entries, "{task}");
        assert_eq!(run.conversation(), Some("2-advise"), "{task}");
        assert_eq!(*run.at_work().borrow(), Some(2), "{task}");
    }

    run.advance().await.expect("there is nothing to do");
    assert!(stage.calls().is_empty());

    // The task asked reports from its own conversation: its report is the answer.
    give(&mut run, &place, "advise", Outcome::Done, vec![]).await;
    assert_eq!(stage.calls(), [ADVICE]);
    assert!(matches!(
        &run.entries()[entries].what,
        What::Report { answers: Some(asker), .. } if asker == "writer"
    ));
    assert_eq!((run.state(), run.status()), ("Write", &Status::Working));
}

/// The task asked that the user sees of `run`.
fn asked(run: &Run<Stage>) -> Option<String> {
    run.detail("flow-1").run.asked
}

/// The run says the task asked while it is the task under way, once the run has acted on the report that asks, and no
/// more once it has answered, the user sent the run to a state, or stopped it.
#[tokio::test]
async fn a_run_says_the_task_asked_until_its_answer() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    assert_eq!(asked(&run), None);

    // Until the run acts on the report, the agent of the state has the run.
    let report = place.report("write", Outcome::NeedsAnswer, asks("advise"));
    let writer = conversation(&run);

    run.report(&writer, report)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(asked(&run), None);
    assert!(run.turns().end(&writer), "{writer} has reported");
    sendable(run.advance())
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(asked(&run).as_deref(), Some("advise"));
    give(&mut run, &place, "advise", Outcome::Done, vec![]).await;
    assert_eq!(asked(&run), None);

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("read"),
    )
    .await;
    assert_eq!(asked(&run).as_deref(), Some("read"));
    run.restart_at("Write", "").await.expect("it goes on");
    assert_eq!(asked(&run), None);

    // A stop writes no report: the question stays the last one of the journal.
    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    assert_eq!(asked(&run).as_deref(), Some("advise"));
    run.stop().await.expect("it stops");
    assert_eq!(run.status(), &Status::Stopped);
    assert_eq!(asked(&run), None);
}

#[tokio::test]
async fn the_task_asked_asks_the_maintainer_and_has_the_run_after_a_stop() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    give(
        &mut run,
        &place,
        "advise",
        Outcome::NeedsDecision,
        vec![question()],
    )
    .await;
    assert_eq!(run.status(), &Status::Asking);
    stage.calls();

    // The maintainer answers the agent that asked them.
    run.say("a").await.expect("it is an answer");
    assert_eq!(stage.calls(), ["send 2 a"]);
    assert!(matches!(
        &run.entries()[2].what,
        What::Answer { answers, .. } if answers == "sage"
    ));

    // It asks nobody else, and its words go to it.
    let other = place.report("advise", Outcome::NeedsAnswer, asks("read"));

    run.report(&conversation(&run), other)
        .await
        .expect_err("it is asked itself");
    run.say("b").await.expect("it is a message");
    assert_eq!(stage.calls(), ["send 2 b"]);

    // After a stop of flow, the journal tells who has the run.
    drop(run);

    let mut run = place.reopen(&stage).await;

    assert_eq!(run.conversation(), Some("2-advise"));
    give(&mut run, &place, "advise", Outcome::Done, vec![]).await;
    assert_eq!(stage.calls(), [ADVICE]);
}

/// flow stops after a report that asks, or answers, and before it acts on it: the run goes on from it.
#[tokio::test]
async fn a_question_or_an_answer_is_acted_on_after_a_stop() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let asks = place.report("write", Outcome::NeedsAnswer, asks("advise"));

    run.report(&conversation(&run), asks)
        .await
        .expect("it is taken");
    drop(run);

    // The turn of the agent that reported is still under way.
    let mut run = place.reopen(&stage).await;

    assert!(run.turns().end("1-write"), "the writer has reported");
    run.advance().await.expect("it goes on");
    assert!(
        stage
            .calls()
            .last()
            .expect("a start")
            .starts_with("start 2 [4thlabs/flow #12 advise]")
    );

    let answer = place.report("advise", Outcome::Done, vec![]);

    run.report(&conversation(&run), answer)
        .await
        .expect("it is taken");
    drop(run);

    let mut run = place.reopen(&stage).await;

    assert!(run.turns().end("2-advise"), "the sage has reported");
    run.advance().await.expect("it goes on");
    assert_eq!(stage.calls(), [ADVICE]);
}

#[tokio::test]
async fn a_task_asked_that_ends_is_started_again_with_the_question() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    stage.calls();
    stage.crash(2);
    run.look().await.expect("it looks");
    assert_eq!(
        run.status(),
        &paused("the agent of advise ended with no report")
    );

    run.restart().await.expect("it restarts");
    assert!(stage.calls()[0].starts_with(&format!(
        "resume 3 [4thlabs/flow #12 advise] Advise.\n\n{QUESTIONED}"
    )));

    // One that fails pauses the run too, and is started again.
    give(&mut run, &place, "advise", Outcome::Failed, vec![]).await;
    assert_eq!(run.status(), &paused("It is so."));
    run.restart().await.expect("it restarts");

    let calls = stage.calls();

    assert_eq!(calls[0], "stop 3");
    assert!(calls[1].starts_with(&format!(
        "resume 4 [4thlabs/flow #12 advise] Advise.\n\n{QUESTIONED}"
    )));
    give(&mut run, &place, "advise", Outcome::Done, vec![]).await;
    assert_eq!(stage.calls(), [ADVICE]);
}

/// The agent that asked ends before the answer: a new process goes on with its conversation, with the answer.
#[tokio::test]
async fn the_task_that_asked_goes_on_with_the_answer() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    stage.calls();
    stage.crash(1);
    give(&mut run, &place, "advise", Outcome::Done, vec![]).await;

    let resumed = ADVICE.replace("send 1", "resume 3 [4thlabs/flow #12 write] (Be brief.)");

    assert_eq!(stage.calls(), [resumed]);
    assert_eq!(run.status(), &Status::Working);
    assert_eq!(run.conversation(), Some("3-write"));

    let ids = stage.ids();

    assert_eq!(ids[2], (ids[0].0, true));
}

/// The agent that asked ends before the answer, and its new process does not start, or flow stops while it starts: a
/// restart gives the answer.
#[tokio::test]
async fn the_answer_to_an_agent_that_does_not_start_again_is_given_by_a_restart() {
    for stops in [false, true] {
        let (place, stage) = (team(), Stage::default());
        let mut run = place.start(&stage).await.expect("it starts");

        give(
            &mut run,
            &place,
            "write",
            Outcome::NeedsAnswer,
            asks("advise"),
        )
        .await;
        stage.calls();
        stage.crash(1);

        let sage = conversation(&run);

        run.report(&sage, place.report("advise", Outcome::Done, vec![]))
            .await
            .expect("it is taken");

        if stops {
            stage.scene.lock().expect("the scene").is_slow = true;

            tokio::select! {
                _ = run.advance() => panic!("the start waits"),
                () = stage.begins.notified() => {}
            }

            drop(run);
            stage.scene.lock().expect("the scene").is_slow = false;
            run = place.reopen(&stage).await;
            run.advance().await.expect("it waits");
        } else {
            stage.fail_with(RunnerError::NoAnswer("no answer".to_owned()));
            run.advance().await.expect("it pauses");
            assert_eq!(run.status(), &paused("no answer"));
        }

        assert!(matches!(run.status(), Status::Paused { .. }), "{stops}");
        assert_eq!(run.conversation(), None, "{stops}");
        assert_eq!(stage.calls(), Vec::<String>::new(), "{stops}");

        run.restart().await.expect("it restarts");

        let resumed = ADVICE.replace("send 1", "resume 3 [4thlabs/flow #12 write] (Be brief.)");

        assert_eq!(stage.calls(), [resumed], "{stops}");
        assert_eq!(run.status(), &Status::Working, "{stops}");
        assert_eq!(run.conversation(), Some("3-write-2"), "{stops}");
    }
}

/// flow stops while the answer starts a process of the agent that asked: the restart, which gives the answer again,
/// stops that process first.
#[tokio::test]
async fn a_process_that_a_cut_answer_left_is_stopped_before_the_next() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    stage.crash(1);

    let sage = conversation(&run);

    run.report(&sage, place.report("advise", Outcome::Done, vec![]))
        .await
        .expect("it is taken");
    stage.calls();
    cut(&stage, run.advance()).await;
    drop(run);

    let resumed = |session: u32| {
        ADVICE.replace(
            "send 1",
            &format!("resume {session} [4thlabs/flow #12 write] (Be brief.)"),
        )
    };

    assert_eq!(stage.calls(), [resumed(3)]);

    let mut run = place.reopen(&stage).await;

    run.restart().await.expect("it restarts");
    assert_eq!(stage.calls(), ["stop 3".to_owned(), resumed(4)]);
    assert_eq!(stage.there(), [2, 4]);
}

/// The agent that asked ends before the answer, and flow has no id of its conversation: its task starts again, and reads
/// the answer in the memory.
#[tokio::test]
async fn the_task_that_asked_starts_again_with_the_answer() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    drop(run);
    forget_conversations(&place);

    let mut run = place.reopen(&stage).await;

    stage.calls();
    stage.crash(1);
    give(&mut run, &place, "advise", Outcome::Done, vec![]).await;
    assert_eq!(
        run.status(),
        &paused("the agent of write ended before the answer to its question: restart its task")
    );

    run.restart().await.expect("it restarts");

    // The question that it asked counts in its turn, which goes on.
    let calls = stage.calls();

    assert!(
        calls[0]
            .starts_with("start 3 [4thlabs/flow #12 write] (Be brief.) Write, with 1 advice.\n\n"),
        "{calls:?}"
    );
    assert!(
        calls[0].ends_with(
            "\n\n- `advise` (none left in this turn)\n- `read` (1 time left in this turn)\n"
        ),
        "{calls:?}"
    );
    assert_eq!(run.conversation(), Some("3-write"));
}

#[tokio::test]
async fn a_run_sent_to_a_state_leaves_its_question() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    stage.calls();

    // Both are stopped: the one that answers, and the one that waits for the answer.
    run.restart_at("Write", "Again.").await.expect("it is sent");

    let calls = stage.calls();

    assert_eq!(calls[..2], ["stop 1", "stop 2"], "{calls:?}");
    assert!(
        calls[2].starts_with("resume 3 [4thlabs/flow #12 write] (Be brief.) Write, with 0 advice.\n\nThe maintainer sent"),
        "{calls:?}"
    );
    assert_eq!((run.state(), run.status()), ("Write", &Status::Working));

    // The count of the questions starts again.
    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    assert!(stage.calls()[0].starts_with(&format!(
        "resume 4 [4thlabs/flow #12 advise] Advise.\n\n{QUESTIONED}"
    )));
}

/// The runner cannot tell whether the agent that asked is there when the answer comes: the run is paused with the answer
/// to give, and a restart gives it.
#[tokio::test]
async fn an_answer_that_cannot_be_given_pauses_the_run() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("read"),
    )
    .await;
    stage.calls();
    stage.scene.lock().expect("the scene").running_fails = true;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!(stage.calls(), ["stop 2"]);
    assert_eq!(run.status(), &paused("it cannot tell"));

    // It waits for the maintainer after a stop of flow too.
    drop(run);

    let mut run = place.reopen(&stage).await;

    assert_eq!(run.status(), &paused("it cannot tell"));
    run.advance().await.expect("it waits");
    assert_eq!(stage.calls(), Vec::<String>::new());

    run.restart().await.expect("it restarts");
    assert_eq!(
        stage.calls(),
        ["send 1 The task `read` answers your question:\n\nIt is so.\n\nGo on with your task."]
    );
    assert_eq!((run.state(), run.status()), ("Write", &Status::Working));
}

/// flow stops while it gives the answer: the agent that asked may have it, and does not get it twice.
#[tokio::test]
async fn an_answer_is_given_once_when_flow_stops_during_it() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let writer = conversation(&run);

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;

    let sage = conversation(&run);

    run.report(&sage, place.report("advise", Outcome::Done, vec![]))
        .await
        .expect("it is taken");
    stage.calls();
    stage.scene.lock().expect("the scene").is_slow = true;

    tokio::select! {
        _ = run.advance() => panic!("the send waits"),
        () = stage.sends.notified() => {}
    }

    drop(run);
    stage.scene.lock().expect("the scene").is_slow = false;
    assert_eq!(stage.calls(), [ADVICE]);

    let mut run = place.reopen(&stage).await;

    run.advance().await.expect("it waits");
    assert_eq!(stage.calls(), Vec::<String>::new());
    assert_eq!(
        run.status(),
        &paused(
            "flow stopped while it gave the agent of write the answer to its question, which it may have: tell it to \
             go on, or restart its task"
        )
    );

    // The task asked has answered: the agent that asked has the run again, and the one that answered no more.
    let late = place.report("advise", Outcome::Done, vec![]);
    let error = run.report(&sage, late).await.expect_err("it has answered");

    assert!(error.to_string().contains(NOT_ITS_TASK), "{error}");

    // The agent had it, and goes on.
    run.report(&writer, place.report("write", Outcome::Done, vec![]))
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    run.advance().await.expect("it goes on");
    assert_eq!(run.state(), "Read");
}

/// The report of the task asked is in, and flow has not acted on it: both agents are stopped all the same.
#[tokio::test]
async fn a_run_sent_to_a_state_stops_the_task_asked_whose_report_is_in() {
    for outcome in [Outcome::NeedsDecision, Outcome::Failed] {
        let (place, stage) = (team(), Stage::default());
        let mut run = place.start(&stage).await.expect("it starts");
        let points = match outcome {
            Outcome::NeedsDecision => vec![question()],
            _ => Vec::new(),
        };

        give(
            &mut run,
            &place,
            "write",
            Outcome::NeedsAnswer,
            asks("advise"),
        )
        .await;
        run.report(&conversation(&run), place.report("advise", outcome, points))
            .await
            .expect("it is taken");
        stage.calls();
        run.restart_at("Write", "Again.").await.expect("it is sent");

        let calls = stage.calls();

        assert_eq!(calls[..2], ["stop 1", "stop 2"], "{outcome:?}: {calls:?}");
        run.stop().await.expect("it stops");
    }
}

/// The task asked keeps its conversation, and the answer cannot be given: after a stop of flow, the run waits for the
/// maintainer still.
#[tokio::test]
async fn a_run_paused_with_an_answer_to_give_stays_paused_after_a_stop() {
    let (place, stage) = (team(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");

    give(
        &mut run,
        &place,
        "write",
        Outcome::NeedsAnswer,
        asks("advise"),
    )
    .await;
    stage.scene.lock().expect("the scene").running_fails = true;
    give(&mut run, &place, "advise", Outcome::Done, vec![]).await;
    assert_eq!(run.status(), &paused("it cannot tell"));
    drop(run);

    let mut run = place.reopen(&stage).await;

    assert_eq!(run.status(), &paused("it cannot tell"));
    run.restart().await.expect("it restarts");
    assert_eq!(stage.calls().last().expect("a send"), ADVICE);
    assert_eq!(run.status(), &Status::Working);
}

fn piece(text: &str) -> Piece {
    Piece {
        text: text.to_owned(),
        left_out: 0,
    }
}

/// A conversation with a text, a tool, its result and the change of a file, then the end of the turn.
fn work() -> Vec<ConversationEvent> {
    let file = EditedFile {
        path: "src/a.rs".to_owned(),
        change: Edited::Changed,
        added: 1,
        removed: 1,
        patch: Some("diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,1 +1,1 @@\n-a\n+b\n".to_owned()),
    };

    vec![
        ConversationEvent::Text {
            text: piece("I *look*."),
        },
        ConversationEvent::Tool {
            id: "t-1".to_owned(),
            name: "Edit".to_owned(),
            input: piece(r#"{"file_path":"src/a.rs"}"#),
        },
        ConversationEvent::Result {
            tool: "t-1".to_owned(),
            text: piece("done"),
            error: false,
        },
        ConversationEvent::Edit {
            tool: "t-1".to_owned(),
            file,
        },
        ConversationEvent::End,
    ]
}

/// The entries of `parts`, as `(place, what)`.
fn entries_of(parts: &[ConversationPart]) -> Vec<(u64, ConversationEvent)> {
    let entries = parts.iter().flat_map(|part| &part.entries);

    entries
        .map(|entry| (entry.place, entry.what.clone()))
        .collect()
}

#[tokio::test]
async fn a_conversation_is_followed_again_from_where_it_was_cut() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let id = stage.ids()[0].0;
    let list = runs.conversations(&name).expect("the run");

    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].id.clone(), list[0].agent.as_str(), list[0].live),
        (id.to_string(), "writer", true)
    );
    assert!(list[0].began.is_some());

    // From now on the reads every 250 ms pass with no wait.
    tokio::time::pause();
    stage.say(id, work());

    let follow = |from| {
        let following = runs.follow(&name, &id.to_string(), from).expect("the run");

        following.expect("its conversation")
    };
    let mut following = follow(0);
    let first = following.next().await.expect("a part").expect("it reads");

    // The stream is cut, and followed again from the last place it gave.
    drop(following);

    let mut following = follow(first.next);
    let second = following.next().await.expect("a part").expect("it reads");
    let mut whole = vec![(0, words("Write #12 on issue-12."))];

    whole.extend((1..).zip(work()));
    assert!(first.more);
    assert_eq!(entries_of(&[first, second.clone()]), whole);

    // Nothing more is there: the following waits.
    let waited = tokio::time::timeout(Duration::from_secs(2), following.next()).await;

    assert!(waited.is_err(), "{waited:?}");

    stage.say(id, [ConversationEvent::End]);

    let third = following.next().await.expect("a part").expect("it reads");

    assert_eq!(entries_of(&[third]), [(6, ConversationEvent::End)]);
}

/// A UI opens a conversation at its end, follows what comes, and goes back to its start meanwhile.
#[tokio::test]
async fn a_conversation_opened_at_its_end_is_read_whole_with_nothing_twice() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let id = stage.ids()[0].0;
    let back = async |reading| {
        let part = runs.conversation(&name, &id.to_string(), reading).await;

        part.expect("the run").expect("it reads")
    };

    // From now on the reads every 250 ms pass with no wait.
    tokio::time::pause();
    stage.say(id, work());
    stage.say(id, work());

    let mut parts = vec![back(Reading::Last).await];
    let following = runs.follow(&name, &id.to_string(), parts[0].next);
    let mut following = following.expect("the run").expect("its conversation");

    assert!(!parts[0].more);

    // Each part back is read after an entry came, and the stream gives that entry.
    while parts[0].first > 0 {
        stage.say(id, [ConversationEvent::End]);

        let before = back(Reading::Before(parts[0].first)).await;
        let next = following.next().await.expect("a part").expect("it reads");

        assert_eq!(before.next, parts[0].first);
        assert_eq!(next.first, parts.last().expect("a part").next);
        parts.insert(0, before);
        parts.push(next);
    }

    let whole = stage.scene.lock().expect("the scene").conversations[&id].clone();

    assert!(whole.len() > 11, "{}", whole.len());
    assert_eq!(entries_of(&parts), (0..).zip(whole).collect::<Vec<_>>());

    let id = id.to_string();
    let refused = runs.conversation(&name, &id, Reading::Before(99)).await;

    assert!(matches!(
        refused.expect("the run"),
        Err(RunError::Runner(RunnerError::Refused { code, .. })) if code == "no_such_place"
    ));
}

#[tokio::test]
async fn the_words_of_the_user_are_in_the_conversation_once_as_theirs() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let id = stage.ids()[0].0.to_string();

    runs.run(&name)
        .await
        .expect("it is there")
        .say("  Look at x.  ")
        .await
        .expect("it is said");

    let part = runs
        .conversation(&name, &id, Reading::From(0))
        .await
        .expect("the run");
    let by_user = ConversationEvent::Words {
        text: piece("  Look at x.  "),
        by: By::User,
    };

    assert_eq!(
        entries_of(&[part.expect("it reads")]),
        [(0, words("Write #12 on issue-12.")), (1, by_user)]
    );
}

#[tokio::test]
async fn words_of_the_user_on_several_lines_are_theirs_once() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let id = stage.ids()[0].0.to_string();
    let said = "Look at x.\n\n- Then at y.\n- Then at z.\n";
    let run = runs.run(&name).await.expect("it is there");

    { run }.say(said).await.expect("it is said");

    let part = runs.conversation(&name, &id, Reading::From(1)).await;
    let by_user = ConversationEvent::Words {
        text: piece(said),
        by: By::User,
    };

    assert_eq!(
        entries_of(&[part.expect("the run").expect("it reads")]),
        [(1, by_user)]
    );
}

/// A conversation is not a log: names that the scrubber of the logs masks are code here, which the user reads.
#[tokio::test]
async fn code_that_names_secrets_is_served_as_it_is() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let id = stage.ids()[0].0;
    let code = "let token = read_token(path)?;\n    password: String,\nAuthorization: Bearer abc\n\
                https://ana:pw@host.example/\n";
    let patch = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,2 @@\n\
                 -let token = read_token(path)?;\n+    password: String,\n Authorization: Bearer abc\n\
                 +https://ana:pw@host.example/\n";
    let said = [
        ConversationEvent::Text { text: piece(code) },
        ConversationEvent::Tool {
            id: "t-1".to_owned(),
            name: "Edit".to_owned(),
            input: piece(&serde_json::json!({ "new_string": code, "password": "p" }).to_string()),
        },
        ConversationEvent::Result {
            tool: "t-1".to_owned(),
            text: piece(code),
            error: false,
        },
        ConversationEvent::Edit {
            tool: "t-1".to_owned(),
            file: EditedFile {
                path: "src/a.rs".to_owned(),
                change: Edited::Changed,
                added: 2,
                removed: 1,
                patch: Some(patch.to_owned()),
            },
        },
    ];

    stage.say(id, said.clone());

    let mut served = Vec::new();

    for from in [1, 4] {
        let part = runs
            .conversation(&name, &id.to_string(), Reading::From(from))
            .await;

        served.extend(part.expect("the run").expect("it reads").entries);
    }

    let served: Vec<_> = served.into_iter().map(|entry| entry.what).collect();

    assert_eq!(served, said);
}

#[tokio::test]
async fn a_long_text_is_cut_at_a_character() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let id = stage.ids()[0].0;

    // A character of two bytes lies across the bound.
    stage.say(
        id,
        [ConversationEvent::Text {
            text: piece(&format!("a{}", "é".repeat(10_000))),
        }],
    );

    let part = runs
        .conversation(&name, &id.to_string(), Reading::From(1))
        .await;
    let part = part.expect("the run").expect("it reads");
    let ConversationEvent::Text { text } = &part.entries[0].what else {
        panic!("{:?}", part.entries[0]);
    };

    assert_eq!(
        (text.text.len(), text.left_out),
        (16 * 1024 - 1, 20_001 - (16 * 1024 - 1))
    );
}

#[tokio::test]
async fn each_task_of_a_stateless_agent_has_its_conversation() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");

    {
        let mut run = runs.run(&name).await.expect("it is there");

        give(&mut run, &place, "write", Outcome::Done, vec![]).await;
        give(&mut run, &place, "read", Outcome::Done, vec![finding()]).await;
        give(&mut run, &place, "mend", Outcome::Done, vec![]).await;
    }

    let ids: Vec<String> = stage.ids().iter().map(|(id, _)| id.to_string()).collect();
    let list = runs.conversations(&name).expect("the run");
    let list: Vec<(&str, &str, bool)> = list
        .iter()
        .map(|talk| (talk.id.as_str(), talk.agent.as_str(), talk.live))
        .collect();

    assert_eq!(
        list,
        [
            (ids[0].as_str(), "writer", true),
            (ids[1].as_str(), "reader", false),
            (ids[2].as_str(), "reader", true),
        ]
    );

    // The conversation of a task that ended can still be read.
    let ended = runs
        .conversation(&name, &ids[1], Reading::From(0))
        .await
        .expect("the run");

    assert_eq!(
        entries_of(&[ended.expect("it reads")]),
        [(0, words("Read."))]
    );

    let unknown = runs
        .conversation(&name, &Uuid::new_v4().to_string(), Reading::From(0))
        .await;

    assert!(
        matches!(unknown, Some(Err(RunError::NoConversation(_)))),
        "{unknown:?}"
    );
    assert!(
        runs.conversation("nothing", &ids[0], Reading::From(0))
            .await
            .is_none()
    );
    assert!(matches!(
        runs.follow(&name, "x", 0),
        Some(Err(RunError::NoConversation(_)))
    ));
}

// A run kept before flow kept each conversation that it began gives those that its kept agents go on with.
#[tokio::test]
async fn a_run_kept_before_the_list_gives_its_kept_conversations() {
    let (place, stage) = (Place::new(), Stage::default());
    let run = place.start(&stage).await.expect("it starts");
    let file = place.path("run").join("run.json");

    drop(run);

    let mut kept: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).expect("it is there")).expect("JSON");

    kept.as_object_mut().expect("an object").remove("began");
    fs::write(&file, kept.to_string()).expect("it writes");

    let run = place.reopen(&stage).await;
    let list = run.conversations();

    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, stage.ids()[0].0.to_string());
    assert_eq!(
        (list[0].agent.as_str(), &list[0].began, list[0].live),
        ("writer", &None, true)
    );
}

// Claude's file stays where the agent worked, when the run forgets a worktree that was removed.
#[tokio::test]
async fn a_conversation_is_read_once_its_worktree_is_forgotten() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let opening = Opening {
        worktree: None,
        ..place.opening()
    };

    stage.scene.lock().expect("the scene").worktree = Some(place.path("worktree"));

    let name = start(&runs, opening).await.expect("it starts");
    let id = stage.ids()[0].0.to_string();

    {
        let mut run = runs.run(&name).await.expect("it is there");

        give(&mut run, &place, "write", Outcome::Done, vec![]).await;
        give(&mut run, &place, "read", Outcome::NothingToDo, vec![]).await;
        assert_eq!(run.status(), &Status::Ended);
        fs::remove_dir_all(place.path("worktree")).expect("it is removed");
        run.restart_at("Write", "")
            .await
            .expect_err("it has no worktree");
        assert_eq!(run.worktree(), None);
    }

    let part = runs
        .conversation(&name, &id, Reading::From(0))
        .await
        .expect("the run");

    assert_eq!(
        entries_of(&[part.expect("it reads")]),
        [(0, words("Write #12 on issue-12."))]
    );
}

#[tokio::test]
async fn words_being_sent_are_the_users_already() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let id = stage.ids()[0].0.to_string();
    let by_user = ConversationEvent::Words {
        text: piece("Look at x."),
        by: By::User,
    };
    let read = async || {
        let part = runs
            .conversation(&name, &id, Reading::From(1))
            .await
            .expect("the run");

        entries_of(&[part.expect("it reads")])
    };

    stage.scene.lock().expect("the scene").is_slow = true;

    let mut run = runs.run(&name).await.expect("it is there");
    let said = tokio::spawn(async move { run.say("Look at x.").await });

    // The agent has them, and the journal does not yet.
    stage.sends.notified().await;
    assert_eq!(read().await, [(1, by_user.clone())]);

    stage.goes_on.notify_one();
    said.await.expect("it ends").expect("it is said");
    assert_eq!(read().await, [(1, by_user)]);
}

// With no answer, they may have reached the agent. Refused, they did not: the same ones are then another's.
#[tokio::test]
async fn words_sent_with_no_answer_are_the_users() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let id = stage.ids()[0].0.to_string();
    let refused = RunnerError::Refused {
        code: "no".to_owned(),
        message: "no".to_owned(),
    };

    for (said, error) in [
        ("Look at x.", RunnerError::NoAnswer("late".to_owned())),
        ("Look at y.", refused),
    ] {
        stage.scene.lock().expect("the scene").send_fails = Some(error.clone());

        let mut run = runs.run(&name).await.expect("it is there");
        let failed = run.say(said).await.expect_err("it fails");

        assert!(matches!(failed, RunError::Runner(failed) if failed == error));
    }

    let part = runs.conversation(&name, &id, Reading::From(1)).await;
    let by = |text, by| ConversationEvent::Words {
        text: piece(text),
        by,
    };

    assert_eq!(
        entries_of(&[part.expect("the run").expect("it reads")]),
        [
            (1, by("Look at x.", By::User)),
            (2, by("Look at y.", By::Flow))
        ]
    );
}

// The program of the agent names its files after the real path of its worktree, which a link may no longer reach.
#[tokio::test]
async fn a_conversation_is_read_in_the_real_path_of_its_worktree() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let link = place.path("link");

    std::os::unix::fs::symlink(place.path("worktree"), &link).expect("a link");

    let opening = Opening {
        worktree: Some(link),
        ..place.opening()
    };
    let name = start(&runs, opening).await.expect("it starts");
    let id = stage.ids()[0].0.to_string();
    let part = runs
        .conversation(&name, &id, Reading::From(0))
        .await
        .expect("the run");

    part.expect("it reads");

    let real = fs::canonicalize(place.path("worktree")).expect("its real path");

    assert_eq!(stage.scene.lock().expect("the scene").reads, [real]);
}

// A cleaned run leaves every list, and its conversations are no longer served, to a stream opened before too.
#[tokio::test]
async fn the_following_of_a_cleaned_run_ends() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let id = stage.ids()[0].0.to_string();
    let following = runs.follow(&name, &id, 0).expect("the run");
    let mut following = following.expect("its conversation");

    following.next().await.expect("a part").expect("it reads");
    runs.run(&name)
        .await
        .expect("it is there")
        .stop()
        .await
        .expect("it stops");
    runs.clean(&name)
        .await
        .expect("the run")
        .expect("it is cleaned");

    // From now on the reads every 250 ms pass with no wait.
    tokio::time::pause();
    let ended = tokio::time::timeout(Duration::from_secs(5), following.next()).await;

    assert!(ended.expect("it ends").is_none());
}

/// Commits every file of `worktree`, as it is.
fn commit_all(worktree: &Path) {
    git(worktree, &["add", "--all"]);
    commit(worktree);
}

/// The changes of the run `name`, which reads them.
async fn changes(runs: &Runs<Stage>, name: &str) -> Result<Changes, ChangesError> {
    runs.changes_of(name).await.expect("it is there")
}

#[tokio::test]
async fn the_changes_of_a_run_are_read_from_git_against_main() {
    let (place, stage) = (Place::new(), Stage::default());
    let worktree = place.path("worktree");
    let file = |name: &str| worktree.join(name);

    fs::write(file("kept"), "a\nb\n").expect("it writes");
    fs::write(file("gone"), "gone\n").expect("it writes");
    fs::write(file("old"), "1\n2\n3\n4\n5\n6\n7\n8\n").expect("it writes");
    commit_all(&worktree);

    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let error = changes(&runs, &name).await.expect_err("it has no main");

    assert!(matches!(error, ChangesError::NoMain(_)), "{error}");
    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );

    let base = git(&worktree, &["rev-parse", "HEAD"]);

    fs::write(file("added"), "new\n").expect("it writes");
    fs::remove_file(file("gone")).expect("it removes");
    git(&worktree, &["mv", "old", "new"]);
    fs::write(file("new"), "1\n2\n3\n4\n5\n6\n7\n8\n9\n").expect("it writes");
    fs::write(file("binary"), b"\0\x01\x02").expect("it writes");
    commit_all(&worktree);

    let head = git(&worktree, &["rev-parse", "HEAD"]);

    fs::write(file("kept"), "a\nc\n").expect("it writes");
    fs::write(file("untracked"), "u\n").expect("it writes");

    let changes = changes(&runs, &name).await.expect("it reads");
    let files: Vec<_> = changes
        .files
        .iter()
        .map(|file| {
            let patch = file.patch.as_deref().map(|patch| patch.lines().last());

            (
                file.path.as_str(),
                file.old_path.as_deref(),
                file.change,
                (file.added, file.removed),
                file.binary,
                patch.map(Option::unwrap_or_default),
            )
        })
        .collect();

    assert_eq!((changes.base, changes.head), (base, head));
    assert_eq!(
        files,
        [
            (
                "added",
                None,
                FileChange::Added,
                (1, 0),
                false,
                Some("+new")
            ),
            ("binary", None, FileChange::Added, (0, 0), true, None),
            (
                "gone",
                None,
                FileChange::Removed,
                (0, 1),
                false,
                Some("-gone")
            ),
            (
                "new",
                Some("old"),
                FileChange::Renamed,
                (1, 0),
                false,
                Some("+9")
            ),
        ]
    );
    assert!(
        changes.files[3]
            .patch
            .as_deref()
            .is_some_and(|patch| patch.starts_with("diff --git a/old b/new\n")),
        "{:?}",
        changes.files[3].patch
    );
    assert_eq!(changes.uncommitted, ["kept", "untracked"]);
    assert_eq!(changes.left_out, 0);
}

/// A remote that renamed its default branch leaves `origin/HEAD` naming a ref that is gone: `origin/main` is then the
/// base, as when there is no `origin/HEAD`.
#[tokio::test]
async fn a_dangling_origin_head_falls_back_to_origin_main() {
    let (place, stage) = (Place::new(), Stage::default());
    let worktree = place.path("worktree");

    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    git(
        &worktree,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/gone",
        ],
    );

    let base = git(&worktree, &["rev-parse", "HEAD"]);

    fs::write(worktree.join("added"), "a\n").expect("it writes");
    commit_all(&worktree);

    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let changes = changes(&runs, &name).await.expect("it reads");
    let paths: Vec<_> = changes
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();

    assert_eq!(changes.base, base);
    assert_eq!(paths, ["added"]);
}

#[tokio::test]
async fn a_large_file_is_folded_with_its_counts() {
    let (place, stage) = (Place::new(), Stage::default());
    let worktree = place.path("worktree");

    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );

    let lines: String = (0..2_001).map(|n| format!("{n}\n")).collect();

    fs::write(worktree.join("large"), lines).expect("it writes");
    fs::write(worktree.join("small"), "s\n").expect("it writes");
    commit_all(&worktree);

    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let changes = changes(&runs, &name).await.expect("it reads");
    let folded: Vec<_> = changes
        .files
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                file.added,
                file.binary,
                file.patch.is_some(),
            )
        })
        .collect();

    assert_eq!(
        folded,
        [("large", 2_001, false, false), ("small", 1, false, true)]
    );
}

#[tokio::test]
async fn a_run_with_no_worktree_has_no_changes() {
    let (place, stage) = (Place::new(), Stage::default());
    let opening = Opening {
        worktree: None,
        ..place.opening()
    };
    let runs = open(&place, &stage).await;
    let name = start(&runs, opening).await.expect("it is there");
    let error = changes(&runs, &name).await.expect_err("it has no worktree");

    assert!(matches!(error, ChangesError::NoWorktree), "{error}");
    assert!(runs.changes_of("flow-13").await.is_none());
}

#[tokio::test]
async fn a_run_whose_worktree_is_gone_has_no_changes() {
    let (place, stage) = (Place::new(), Stage::default());
    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");

    fs::remove_dir_all(place.path("worktree")).expect("it removes");

    let error = changes(&runs, &name).await.expect_err("it is gone");

    assert!(matches!(error, ChangesError::Gone(_)), "{error}");
}

#[tokio::test]
async fn the_patches_of_one_answer_are_bounded() {
    let (place, stage) = (Place::new(), Stage::default());
    let worktree = place.path("worktree");

    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );

    // Each one under the bounds of a file, all of them over the 1 MiB of one answer.
    let lines: String = (0..1_000).map(|n| format!("{n:059}\n")).collect();

    for n in 0..20 {
        fs::write(worktree.join(format!("{n:02}")), &lines).expect("it writes");
    }

    commit_all(&worktree);

    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let changes = changes(&runs, &name).await.expect("it reads");
    let with_patch = changes.files.iter().filter(|file| file.patch.is_some());
    let bytes: usize = with_patch
        .clone()
        .filter_map(|file| file.patch.as_ref())
        .map(String::len)
        .sum();

    assert_eq!(changes.files.len(), 20);
    assert!(changes.files.iter().all(|file| file.added == 1_000));
    assert_eq!(with_patch.count(), 17);
    assert!(changes.files[17..].iter().all(|file| file.patch.is_none()));
    assert!(bytes <= 1024 * 1024, "{bytes}");
}

/// The text of a file of too many lines to be shown, and over the 1 MiB of the patches of one answer.
fn over_the_patches() -> String {
    (0..3_000).map(|n| format!("{n:0399}\n")).collect()
}

/// The path of each file of `changes`, and whether it has its patch.
fn with_patch(changes: &Changes) -> Vec<(&str, bool)> {
    let files = changes.files.iter();

    files
        .map(|file| (file.path.as_str(), file.patch.is_some()))
        .collect()
}

#[tokio::test]
async fn a_file_folded_by_its_lines_spends_none_of_the_bytes_of_the_patches() {
    let (place, stage) = (Place::new(), Stage::default());
    let worktree = place.path("worktree");

    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );

    // First in the order of git.
    fs::write(worktree.join("a lock"), over_the_patches()).expect("it writes");
    fs::write(worktree.join("b"), "b\n").expect("it writes");
    commit_all(&worktree);

    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let changes = changes(&runs, &name).await.expect("it reads");
    let patches: Vec<_> = changes
        .files
        .iter()
        .map(|file| (file.path.as_str(), file.added, file.patch.is_some()))
        .collect();

    assert_eq!(patches, [("a lock", 3_000, false), ("b", 1, true)]);
}

/// The pathspec of a file that became a folder would leave out what is under it too: the file keeps its place in the
/// read of the patch, and the large one before it still spends nothing of it.
#[tokio::test]
async fn a_file_that_became_a_folder_leaves_out_no_file_under_it() {
    let (place, stage) = (Place::new(), Stage::default());
    let worktree = place.path("worktree");
    let numbers: String = (0..3_000).map(|n| format!("{n}\n")).collect();

    fs::write(worktree.join("data"), numbers).expect("it writes");
    commit_all(&worktree);
    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    fs::write(worktree.join("a lock"), over_the_patches()).expect("it writes");
    fs::remove_file(worktree.join("data")).expect("it removes");
    fs::create_dir(worktree.join("data")).expect("a folder");
    fs::write(worktree.join("data/a.txt"), "a\n").expect("it writes");
    commit_all(&worktree);

    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let changes = changes(&runs, &name).await.expect("it reads");

    assert_eq!(
        with_patch(&changes),
        [("a lock", false), ("data", false), ("data/a.txt", true)]
    );
}

/// A worktree that is a folder below the top of its repository: git lists every path from the top, and each read names
/// a file the same way, whatever the settings of git say.
#[tokio::test]
async fn the_changes_of_a_folder_of_a_repository_are_named_from_its_top() {
    let (place, stage) = (Place::new(), Stage::default());
    let worktree = place.path("worktree");

    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    git(&worktree, &["config", "diff.relative", "true"]);
    fs::create_dir(worktree.join("sub")).expect("a folder");
    fs::write(worktree.join("a lock"), over_the_patches()).expect("it writes");
    fs::write(worktree.join("sub/b"), "b\n").expect("it writes");
    commit_all(&worktree);
    fs::write(worktree.join("sub/b"), "changed again\n").expect("it writes");
    fs::write(worktree.join("notes"), "notes\n").expect("it writes");

    let runs = open(&place, &stage).await;
    let opening = Opening {
        worktree: Some(worktree.join("sub")),
        ..place.opening()
    };
    let name = start(&runs, opening).await.expect("it starts");
    let changes = changes(&runs, &name).await.expect("it reads");

    assert_eq!(with_patch(&changes), [("a lock", false), ("sub/b", true)]);
    assert_eq!(changes.uncommitted, ["sub/b", "notes"]);
}

/// Each way to tell git to ignore the submodule `sub`: by the settings, here of its repository, and by the
/// `.gitmodules` that the repository commits.
const IGNORES: [&[&str]; 2] = [
    &["config", "diff.ignoreSubmodules", "all"],
    &[
        "config",
        "--file=.gitmodules",
        "submodule.sub.ignore",
        "all",
    ],
];

/// Commits in `worktree` its submodule `sub` at the last commit of it.
fn commit_submodule(worktree: &Path) {
    let head = git(&worktree.join("sub"), &["rev-parse", "HEAD"]);
    let entry = format!("160000,{head},sub");

    git(worktree, &["update-index", "--add", "--cacheinfo", &entry]);
    commit(worktree);
}

/// The worktree of `place`, whose main holds the submodule `sub`. `ignore`, one of [`IGNORES`], tells git to ignore it.
fn with_submodule(place: &Place, ignore: &[&str]) -> PathBuf {
    let worktree = place.path("worktree");

    git(&worktree, &["init", "--quiet", "sub"]);
    commit(&worktree.join("sub"));
    fs::write(
        worktree.join(".gitmodules"),
        "[submodule \"sub\"]\n\tpath = sub\n\turl = ../sub\n",
    )
    .expect("it writes");
    git(&worktree, ignore);
    git(&worktree, &["add", ".gitmodules"]);
    commit_submodule(&worktree);
    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    worktree
}

#[tokio::test]
async fn a_submodule_alone_is_a_change_whatever_is_told_to_ignore_it() {
    for ignore in IGNORES {
        let (place, stage) = (Place::new(), Stage::default());
        let worktree = with_submodule(&place, ignore);

        commit(&worktree.join("sub"));
        commit_submodule(&worktree);

        let runs = open(&place, &stage).await;
        let name = start(&runs, place.opening()).await.expect("it starts");
        let changes = changes(&runs, &name).await.expect("it reads");
        let [file] = changes.files.as_slice() else {
            panic!("{ignore:?}: {changes:?}");
        };
        let head = git(&worktree.join("sub"), &["rev-parse", "HEAD"]);
        let patch = file.patch.as_deref().expect("a patch");

        assert_eq!(
            (file.path.as_str(), file.change, file.added, file.removed),
            ("sub", FileChange::Changed, 1, 1)
        );
        assert!(
            patch.ends_with(&format!("+Subproject commit {head}\n")),
            "{patch}"
        );
        assert!(changes.uncommitted.is_empty(), "{changes:?}");
    }
}

#[tokio::test]
async fn a_submodule_that_moved_in_no_commit_is_told_whatever_is_told_to_ignore_it() {
    for ignore in IGNORES {
        let (place, stage) = (Place::new(), Stage::default());
        let worktree = with_submodule(&place, ignore);

        commit(&worktree.join("sub"));

        let runs = open(&place, &stage).await;
        let name = start(&runs, place.opening()).await.expect("it starts");
        let changes = changes(&runs, &name).await.expect("it reads");

        assert_eq!(changes.uncommitted, ["sub"], "{ignore:?}");
        assert!(changes.files.is_empty(), "{changes:?}");
    }
}

/// Past the rename limit of git, the listing pairs no rename, while a read of the patch that leaves out a folded file
/// would pair them: each file still shows its own patch.
#[tokio::test]
async fn a_patch_stays_with_its_file_past_the_rename_limit() {
    let (place, stage) = (Place::new(), Stage::default());
    let worktree = place.path("worktree");
    let write = |name: &str, text: &str| fs::write(worktree.join(name), text).expect("it writes");
    let moved = |n: u32| -> String { (1..=20).map(|line| format!("f{n} line {line}\n")).collect() };

    git(&worktree, &["config", "diff.renameLimit", "3"]);

    for n in 1..=3 {
        write(&format!("old{n}"), &moved(n));
    }

    write("z", "keep\n");
    commit_all(&worktree);
    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );

    for n in 1..=3 {
        fs::remove_file(worktree.join(format!("old{n}"))).expect("it removes");
        write(&format!("new{n}"), &format!("{}f{n} line 21\n", moved(n)));
    }

    write(
        "big",
        &(0..2_500).map(|n| format!("{n}\n")).collect::<String>(),
    );
    write("z", "changed\n");
    commit_all(&worktree);

    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let changes = changes(&runs, &name).await.expect("it reads");
    let files: Vec<_> = changes
        .files
        .iter()
        .map(|file| {
            let patch = file.patch.as_deref();

            (
                file.path.as_str(),
                file.change,
                patch.and_then(|patch| patch.lines().next()),
                patch.and_then(|patch| patch.lines().last()),
            )
        })
        .collect();

    assert_eq!(
        files,
        [
            ("big", FileChange::Added, None, None),
            (
                "new1",
                FileChange::Added,
                Some("diff --git a/new1 b/new1"),
                Some("+f1 line 21")
            ),
            (
                "new2",
                FileChange::Added,
                Some("diff --git a/new2 b/new2"),
                Some("+f2 line 21")
            ),
            (
                "new3",
                FileChange::Added,
                Some("diff --git a/new3 b/new3"),
                Some("+f3 line 21")
            ),
            (
                "old1",
                FileChange::Removed,
                Some("diff --git a/old1 b/old1"),
                Some("-f1 line 20")
            ),
            (
                "old2",
                FileChange::Removed,
                Some("diff --git a/old2 b/old2"),
                Some("-f2 line 20")
            ),
            (
                "old3",
                FileChange::Removed,
                Some("diff --git a/old3 b/old3"),
                Some("-f3 line 20")
            ),
            (
                "z",
                FileChange::Changed,
                Some("diff --git a/z b/z"),
                Some("+changed")
            ),
        ]
    );
}

/// Past the rename limit of git, a read of the patch that leaves out the folded files pairs a rename that the listing
/// does not, and is cut before any file gets its patch: the patch is read again, and each file gets its own.
#[tokio::test]
async fn a_patch_stays_with_its_file_when_the_read_is_cut_past_the_rename_limit() {
    let (place, stage) = (Place::new(), Stage::default());
    let worktree = place.path("worktree");
    let write = |name: &str, text: &str| fs::write(worktree.join(name), text).expect("it writes");
    let lines =
        |n: usize, line: &dyn Fn(usize) -> String| -> String { (1..=n).map(line).collect() };
    let old = lines(20, &|n| format!("line {n}\n"));

    git(&worktree, &["config", "diff.renameLimit", "2"]);
    write("old", &old);
    write("gone", &lines(3_000, &|n| format!("{n}\n")));
    commit_all(&worktree);
    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    fs::remove_file(worktree.join("old")).expect("it removes");
    fs::remove_file(worktree.join("gone")).expect("it removes");
    write("new", &format!("{old}one more\n"));
    write("added2", &lines(3_000, &|n| format!("a{n}\n")));
    // Over the 1 MiB of the patches of one answer, in few lines: the read is cut inside it.
    write(
        "zbig",
        &lines(100, &|_| format!("{}\n", "x".repeat(12_000))),
    );
    commit_all(&worktree);

    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let changes = changes(&runs, &name).await.expect("it reads");
    let files: Vec<_> = changes
        .files
        .iter()
        .map(|file| {
            let patch = file.patch.as_deref();

            (
                file.path.as_str(),
                patch.and_then(|patch| patch.lines().next()),
                patch.and_then(|patch| patch.lines().last()),
            )
        })
        .collect();

    assert_eq!(
        files,
        [
            ("added2", None, None),
            ("gone", None, None),
            ("new", Some("diff --git a/new b/new"), Some("+one more")),
            ("old", Some("diff --git a/old b/old"), Some("-line 20")),
            ("zbig", None, None),
        ]
    );
}

/// Each file whose patch is unusual is followed by a file whose patch is known: each one keeps its own.
#[tokio::test]
async fn each_file_keeps_its_own_patch() {
    let (place, stage) = (Place::new(), Stage::default());
    let worktree = place.path("worktree");
    let write = |name: &str, text: &str| fs::write(worktree.join(name), text).expect("it writes");
    let cases = ["1", "2", "3", "4", "5", "6"];

    write("1-mode", "m\n");
    write("6-link", "l\n");

    for case in cases {
        write(&format!("{case}-z"), "z\n");
    }

    commit_all(&worktree);
    git(
        &worktree,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );

    let head = git(&worktree, &["rev-parse", "HEAD"]);

    write("2-empty", "");
    write("3 space", "s\n");
    write("4\nline", "n\n");

    for case in cases {
        write(&format!("{case}-z"), &format!("z\n{case}\n"));
    }

    git(&worktree, &["add", "--all"]);
    git(&worktree, &["update-index", "--chmod=+x", "1-mode"]);
    git(
        &worktree,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{head},5-sub"),
        ],
    );

    // A file that becomes a link: git gives it as a removal, then an addition.
    let target = git(&worktree, &["hash-object", "-w", "--path=6-link", "6-z"]);

    git(
        &worktree,
        &[
            "update-index",
            "--cacheinfo",
            &format!("120000,{target},6-link"),
        ],
    );
    commit(&worktree);

    let runs = open(&place, &stage).await;
    let name = start(&runs, place.opening()).await.expect("it starts");
    let changes = changes(&runs, &name).await.expect("it reads");
    let files: Vec<_> = changes
        .files
        .iter()
        .map(|file| {
            let patch = file.patch.as_deref().expect("a patch");

            (
                file.path.as_str(),
                file.change,
                (file.added, file.removed),
                patch.matches("diff --git ").count(),
                patch.lines().last().expect("a line"),
            )
        })
        .collect();
    let subproject = format!("+Subproject commit {head}");

    assert_eq!(
        files,
        [
            ("1-mode", FileChange::Changed, (0, 0), 1, "new mode 100755"),
            ("1-z", FileChange::Changed, (1, 0), 1, "+1"),
            (
                "2-empty",
                FileChange::Added,
                (0, 0),
                1,
                "index 0000000..e69de29"
            ),
            ("2-z", FileChange::Changed, (1, 0), 1, "+2"),
            ("3 space", FileChange::Added, (1, 0), 1, "+s"),
            ("3-z", FileChange::Changed, (1, 0), 1, "+3"),
            ("4\nline", FileChange::Added, (1, 0), 1, "+n"),
            ("4-z", FileChange::Changed, (1, 0), 1, "+4"),
            ("5-sub", FileChange::Added, (1, 0), 1, subproject.as_str()),
            ("5-z", FileChange::Changed, (1, 0), 1, "+5"),
            ("6-link", FileChange::Changed, (2, 1), 2, "+6"),
            ("6-z", FileChange::Changed, (1, 0), 1, "+6"),
        ]
    );
}

/// Runs of `place` with nothing in them, and a stage that makes the worktree of each run.
async fn board(place: &Place) -> (Stage, Runs<Stage>) {
    let stage = Stage::default();

    stage.scene.lock().expect("the scene").worktree = Some(place.path("worktree"));

    let runs = open(place, &stage).await;

    (stage, runs)
}

/// What a ticket on `subject` opens, in a worktree that flow makes.
fn ticket_on(place: &Place, subject: &str) -> Opening {
    Opening {
        subject: subject.parse().expect("a subject"),
        worktree: None,
        ..place.opening()
    }
}

/// Adds a ticket on `subject`, which waits for the runs `after`. Gives its name.
async fn add(
    runs: &Runs<Stage>,
    place: &Place,
    subject: &str,
    after: &[&str],
) -> Result<String, RunError> {
    let after = after.iter().map(|&name| name.to_owned()).collect();

    runs.add_ticket(ticket_on(place, subject), after).await
}

/// The names of the runs of the list.
fn listed(runs: &Runs<Stage>) -> Vec<String> {
    runs.views().into_iter().map(|run| run.name).collect()
}

/// The names of the tickets, in their order.
fn tickets(runs: &Runs<Stage>) -> Vec<String> {
    runs.tickets()
        .into_iter()
        .map(|ticket| ticket.name)
        .collect()
}

/// The user says that the work of the run `name` is merged, which is taken.
async fn merged(runs: &Runs<Stage>, name: &str) -> Vec<String> {
    let merged = runs.merged(name).await.expect("it is known");

    merged.expect("it is over")
}

/// What `tickets.json` of `place` holds, which `change` changes. The runs must be dropped.
fn change_tickets(place: &Place, change: impl FnOnce(&mut serde_json::Value)) {
    let file = place.path("runs/tickets.json");
    let text = fs::read_to_string(&file).expect("it is there");
    let mut tickets: serde_json::Value = serde_json::from_str(&text).expect("JSON");

    change(&mut tickets);
    fs::write(&file, tickets.to_string()).expect("it writes");
}

#[tokio::test]
async fn a_ticket_to_sort_never_starts() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let opening = Opening {
        title: Some("The board".parse().expect("a title")),
        ..ticket_on(&place, "#1")
    };
    let name = runs.add_ticket(opening, vec![]).await.expect("it is added");

    assert_eq!(name, "flow-1");
    runs.launch().await;

    let shown = runs.tickets();

    assert_eq!(shown.len(), 1);
    assert!(shown[0].to_sort);
    assert!(shown[0].after.is_empty() && shown[0].waits_for.is_empty());
    assert_eq!(shown[0].run.subject, "#1");
    assert_eq!(shown[0].run.title.as_deref(), Some("The board"));
    assert_eq!(shown[0].run.brief, "#12");
    assert_eq!(shown[0].run.worktree, None);

    // A client that does not know the tickets does not see it, and the tools on one run find it.
    assert!(listed(&runs).is_empty());
    assert_eq!(runs.detail(&name), None);
    assert!(runs.run(&name).await.is_some());
    assert!(runs.waiting().await.is_empty());

    // Nor does it start once flow is there again.
    leave(runs, &name).await;

    let runs = open(&place, &stage).await;

    runs.launch().await;
    assert_eq!(runs.tickets(), shown);
    assert!(listed(&runs).is_empty());
    assert_eq!(stage.calls(), Vec::<String>::new());
}

/// A run that the user starts is a ticket until it starts, which waits for nothing.
#[tokio::test]
async fn a_run_put_in_the_queue_is_a_ticket_until_it_starts() {
    let place = Place::new();
    let (_, runs) = board(&place).await;

    add(&runs, &place, "#2", &[]).await.expect("it is added");

    let (name, held) = runs
        .queue(ticket_on(&place, "#1"))
        .await
        .expect("it is queued");

    // With no wait for who has the run.
    assert_eq!(tickets(&runs), ["flow-2", "flow-1"], "the oldest first");
    assert!(!runs.tickets()[1].to_sort);
    assert_eq!(listed(&runs), ["flow-1"]);
    drop(held);

    runs.launch().await;
    assert_eq!(tickets(&runs), ["flow-2"]);
    assert_eq!(listed(&runs), ["flow-1"]);

    // Nor is it one when it goes back to the queue after its end: it is in the list, and is not cleaned there.
    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    drop(run);

    let restarted = runs.restart(&name, Some("Read"), None).await;

    drop(restarted.expect("it is there").expect("it goes on"));
    assert_eq!(tickets(&runs), ["flow-2"]);
    assert_eq!(listed(&runs), ["flow-1"]);

    let cleaned = runs.clean(&name).await.expect("it is there");

    assert!(cleaned.is_err(), "its work goes on");
}

#[tokio::test]
async fn a_ticket_waits_until_the_work_of_the_others_is_merged() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let first = start(&runs, ticket_on(&place, "#1"))
        .await
        .expect("it starts");

    for (subject, after) in [
        ("#2", vec!["flow-1", "flow-1"]),
        ("#3", vec!["flow-1", "flow-2"]),
        ("#4", vec!["flow-1"]),
    ] {
        let added = add(&runs, &place, subject, &after).await;

        added.expect("it is added");
    }

    let shown = runs.tickets();

    assert_eq!(tickets(&runs), ["flow-2", "flow-3", "flow-4"]);
    assert_eq!(shown[0].after, ["flow-1"]);
    assert_eq!(shown[1].waits_for, ["flow-1", "flow-2"]);
    assert_eq!(listed(&runs), ["flow-1"]);
    leave(runs, &first).await;

    // The user let two of them start.
    change_tickets(&place, |tickets| {
        tickets["to_sort"] = serde_json::json!(["flow-4"]);
    });

    let runs = open(&place, &stage).await;

    stage.calls();
    runs.launch().await;
    assert_eq!(listed(&runs), ["flow-1"]);

    // The run stops, and its work is not merged: nothing starts.
    let mut run = runs.run(&first).await.expect("it is there");

    run.stop().await.expect("it stops");
    drop(run);
    runs.launch().await;
    assert_eq!(listed(&runs), ["flow-1"]);

    // Nor once it is cleaned.
    let cleaned = runs.clean(&first).await.expect("it is there");

    cleaned.expect("it is cleaned");
    runs.launch().await;
    assert!(listed(&runs).is_empty());
    assert_eq!(runs.tickets()[0].waits_for, ["flow-1"]);
    assert_eq!(stage.calls(), ["stop 1", "remove"]);

    // Once it is merged, the one that waited for it alone is in the queue, and starts.
    let mut changes = runs.changes();

    assert_eq!(merged(&runs, &first).await, ["flow-2"]);
    assert_eq!(
        told(&mut changes),
        ["flow-1", "flow-2"].map(|name| Change::Run {
            name: name.to_owned()
        })
    );
    assert_eq!(listed(&runs), ["flow-2"]);
    assert_eq!(merged(&runs, &first).await, Vec::<String>::new());
    runs.launch().await;
    assert_eq!(tickets(&runs), ["flow-3", "flow-4"]);
    assert_eq!(runs.tickets()[0].after, ["flow-1", "flow-2"]);
    assert_eq!(runs.tickets()[0].waits_for, ["flow-2"]);
    assert!(runs.tickets()[1].waits_for.is_empty(), "it is to sort");
}

#[tokio::test]
async fn the_work_of_a_run_is_merged_once_it_is_over() {
    let place = Place::new();
    let (_, runs) = board(&place).await;
    let name = start(&runs, ticket_on(&place, "#1"))
        .await
        .expect("it starts");
    let refusal = async |name: &str| {
        let said = runs.merged(name).await.expect("it is known");

        said.expect_err("it is not over").to_string()
    };

    add(&runs, &place, "#2", &[&name])
        .await
        .expect("it is added");

    // Not one at work, nor a ticket.
    assert!(refusal(&name).await.starts_with("the run is at work: "));
    assert!(
        refusal("flow-2")
            .await
            .starts_with("the run is not started: ")
    );
    assert_eq!(runs.tickets()[0].waits_for, ["flow-1"]);

    for unknown in ["flow-9", "..", "cleaned", ""] {
        assert!(runs.merged(unknown).await.is_none(), "{unknown:?}");
    }

    let mut run = runs.run(&name).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!(*run.status(), Status::Ended);
    drop(run);

    // The ticket is still to sort, so it is not in the queue by it.
    assert_eq!(merged(&runs, &name).await, Vec::<String>::new());
    assert!(runs.tickets()[0].waits_for.is_empty());
    runs.launch().await;
    assert_eq!(listed(&runs), ["flow-1"]);

    // What comes after a run merged already waits for nothing.
    let cleaned = runs.clean(&name).await.expect("it is there");

    cleaned.expect("it is cleaned");
    add(&runs, &place, "#3", &[&name])
        .await
        .expect("it is added");
    assert_eq!(runs.tickets()[1].after, ["flow-1"]);
    assert!(runs.tickets()[1].waits_for.is_empty());
}

#[tokio::test]
async fn a_ticket_names_only_runs_that_flow_knows() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let name = start(&runs, ticket_on(&place, "#1"))
        .await
        .expect("it starts");

    for unknown in ["flow-9", "flow-2", "../runs", "cleaned", ""] {
        let error = add(&runs, &place, "#2", &[&name, unknown])
            .await
            .expect_err("no run has the name");

        assert_eq!(error.to_string(), format!("flow has no run {unknown:?}"));
    }

    assert!(runs.tickets().is_empty());
    assert!(!place.path("runs/flow-2").exists());
    assert!(!place.path("runs/tickets.json").exists(), "nothing changed");

    // One that cannot be made leaves nothing of it.
    let opening = Opening {
        workflow: "none".to_owned(),
        ..ticket_on(&place, "#2")
    };
    let error = runs.add_ticket(opening, vec![name]).await;

    assert!(
        error
            .expect_err("it has no workflow")
            .to_string()
            .contains("names no workflow")
    );
    assert!(!place.path("runs/flow-2").exists());

    // The run of its name that the user starts is in the queue.
    stage.calls();

    let name = start(&runs, ticket_on(&place, "#2"))
        .await
        .expect("it starts");

    assert_eq!(name, "flow-2");
    assert!(runs.tickets().is_empty());
    assert_eq!(stage.calls().len(), 2, "its worktree, then its agent");
}

#[tokio::test]
async fn a_ticket_is_taken_away_by_a_clean() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let name = add(&runs, &place, "#1", &[]).await.expect("it is added");

    add(&runs, &place, "#2", &[&name])
        .await
        .expect("it is added");

    let cleaned = runs.clean(&name).await.expect("it is there");

    assert_eq!(
        cleaned.expect("it is cleaned"),
        place.path("runs/cleaned/flow-1")
    );
    assert_eq!(tickets(&runs), ["flow-2"]);

    // What waited for it still does, and its name is not given again.
    assert_eq!(runs.tickets()[0].waits_for, ["flow-1"]);

    let again = add(&runs, &place, "#1", &[]).await.expect("it is added");

    assert_eq!(again, "flow-1-2");

    // A run of the queue that did not start is a ticket too, and a launch that picked it finds it stopped.
    let (name, held) = runs
        .queue(ticket_on(&place, "#3"))
        .await
        .expect("it is queued");
    let (cleaned, ()) = tokio::join!(biased; runs.clean(&name), async {
        drop(held);
        runs.launch().await;
    });

    cleaned.expect("it is there").expect("it is cleaned");
    assert_eq!(stage.calls(), Vec::<String>::new());

    // One that is stopped is in the list until it is cleaned, and is no ticket any more.
    let mut run = runs.run("flow-2").await.expect("it is there");

    run.stop().await.expect("it stops");
    drop(run);
    assert_eq!(listed(&runs), ["flow-2"]);
    assert_eq!(tickets(&runs), ["flow-1-2"]);

    let cleaned = runs.clean("flow-2").await.expect("it is there");

    cleaned.expect("it is cleaned");
    change_tickets(&place, |tickets| {
        assert_eq!(tickets["to_sort"], serde_json::json!(["flow-1-2"]));
        assert_eq!(tickets["after"], serde_json::json!({}));
    });
}

/// A run written before the tickets does not say whether it started: its status and its journal tell it.
#[tokio::test]
async fn a_run_written_before_the_tickets_opens() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let ended = start(&runs, ticket_on(&place, "#1"))
        .await
        .expect("it starts");
    let mut run = runs.run(&ended).await.expect("it is there");

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    drop(run);

    let (queued, held) = runs
        .queue(ticket_on(&place, "#2"))
        .await
        .expect("it is queued");

    drop(held);

    let mut ends = Vec::new();

    for name in [&ended, &queued] {
        ends.push(runs.run(name).await.expect("it is there").at_work());
    }

    drop(runs);

    for mut end in ends {
        while end.changed().await.is_ok() {}
    }

    for name in [&ended, &queued] {
        let file = place.path(&format!("runs/{name}/run.json"));
        let text = fs::read_to_string(&file).expect("it is there");
        let mut kept: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        let started = kept.as_object_mut().expect("an object").remove("started");

        assert_eq!(started, Some(serde_json::json!(name == &ended)));
        fs::write(&file, kept.to_string()).expect("it writes");
    }

    assert!(!place.path("runs/tickets.json").exists());

    let runs = open(&place, &stage).await;

    assert_eq!(listed(&runs), ["flow-1", "flow-2"]);
    assert_eq!(tickets(&runs), ["flow-2"]);

    let restarted = runs.restart(&ended, Some("Read"), None).await;

    drop(restarted.expect("it is there").expect("it goes on"));
    assert_eq!(tickets(&runs), ["flow-2"], "the other one started");
    stage.calls();
    runs.launch().await;
    assert!(tickets(&runs).is_empty());
    assert!(stage.calls()[0].starts_with("start 3 [4thlabs/flow #1 read]"));
}

/// The words of a restart are in the journal of a ticket: it is one all the same, once flow is there again.
#[tokio::test]
async fn a_ticket_sent_to_a_state_is_still_to_sort() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let name = add(&runs, &place, "#1", &[]).await.expect("it is added");
    let restarted = runs.restart(&name, Some("Read"), None).await;

    drop(restarted.expect("it is there").expect("it stays there"));
    leave(runs, &name).await;

    let runs = open(&place, &stage).await;

    runs.launch().await;
    assert_eq!(tickets(&runs), ["flow-1"]);
    assert!(listed(&runs).is_empty());
    assert_eq!(stage.calls(), Vec::<String>::new());
}

/// What is to sort would else start.
#[tokio::test]
async fn flow_does_not_start_when_the_file_of_the_tickets_is_wrong() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let name = add(&runs, &place, "#1", &[]).await.expect("it is added");

    leave(runs, &name).await;
    fs::write(place.path("runs/tickets.json"), "{").expect("it writes");

    let folder = place.path("runs");
    let opened = Runs::open(stage, place.0.path(), &folder, nobody(), 9).await;
    let error = opened.expect_err("it is wrong").to_string();

    assert!(error.contains("tickets.json"), "{error}");
}
