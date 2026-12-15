//! Goes through runs with a made-up runner, which starts no agent.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

use flow_api::{Outcome, Point, Report, Severity};
use flow_core::journal::What;
use flow_core::run::{Opening, RunError, Status};
use flow_core::runner::{RunnerError, Start};
use flow_core::workflow::Loaded;
use flow_core::{Run, Runner, Runs};
use tempfile::TempDir;

/// A workflow where `writer` keeps its conversation, and `reader` does not.
const WORKFLOW: &str = r#"
first = "Write"

[let]
wrong = "report.points.filter(p, p.kind == 'finding')"

[agents]
writer = { cli = "claude", model = "opus", effort = "high", keep = true, system = ["rules.md"] }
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
"#;

/// A runner whose agents do nothing. An agent is its number, from 1.
#[derive(Debug, Clone, Default)]
struct Stage(Arc<Mutex<Scene>>);

#[derive(Debug, Default)]
struct Scene {
    /// What was asked since the last look.
    calls: Vec<String>,
    started: u32,
    there: BTreeSet<u32>,
    /// The agents that cannot be stopped.
    stubborn: BTreeSet<u32>,
    /// Why the next start fails.
    fails: Option<String>,
}

impl Stage {
    /// What was asked since the last time.
    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().expect("the scene").calls)
    }

    /// The agent `session` ends on its own.
    fn crash(&self, session: u32) {
        self.0.lock().expect("the scene").there.remove(&session);
    }

    /// Only the agents `sessions` cannot be stopped.
    fn hold(&self, sessions: &[u32]) {
        self.0.lock().expect("the scene").stubborn = sessions.iter().copied().collect();
    }

    fn fail_next(&self, why: &str) {
        self.0.lock().expect("the scene").fails = Some(why.to_owned());
    }
}

impl Runner for Stage {
    type Session = u32;

    async fn start(&self, start: Start<'_>) -> Result<u32, RunnerError> {
        for path in [start.worktree, start.prompt] {
            assert!(path.is_absolute(), "{}", path.display());
        }

        let prompt = fs::read_to_string(start.prompt).expect("the prompt");
        let system = start
            .system
            .map(|file| fs::read_to_string(file).expect("the system"));
        let mut scene = self.0.lock().expect("the scene");

        if let Some(why) = scene.fails.take() {
            return Err(RunnerError::Start(why));
        }

        scene.started += 1;

        let session = scene.started;

        scene.there.insert(session);
        scene.calls.push(format!(
            "start {session} [{}] {}{prompt}",
            start.title,
            system.map_or_else(String::new, |system| format!("({system}) "))
        ));
        Ok(session)
    }

    async fn send(&self, session: &u32, text: &str) -> Result<(), RunnerError> {
        let mut scene = self.0.lock().expect("the scene");

        if !scene.there.contains(session) {
            return Err(RunnerError::NoAnswer("it has ended".to_owned()));
        }

        scene.calls.push(format!("send {session} {text}"));
        Ok(())
    }

    async fn is_running(&self, session: &u32) -> Result<bool, RunnerError> {
        Ok(self.0.lock().expect("the scene").there.contains(session))
    }

    async fn stop(&self, session: &u32) -> Result<(), RunnerError> {
        let mut scene = self.0.lock().expect("the scene");

        if scene.stubborn.contains(session) {
            return Err(RunnerError::NoAnswer("it holds on".to_owned()));
        }

        scene.there.remove(session);
        scene.calls.push(format!("stop {session}"));
        Ok(())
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
            ("write.md", "Write {{run.subject}} on {{run.branch}}."),
            ("mend.md", "Mend {{size(wrong)}}."),
            ("read.md", "Read."),
        ] {
            fs::write(workflow.join(file), text).expect("it writes");
        }

        git(&worktree, &["init", "--quiet", "--initial-branch=issue-12"]);
        commit(&worktree);
        place
    }

    fn path(&self, name: &str) -> std::path::PathBuf {
        self.0.path().join(name)
    }

    async fn start(&self, stage: &Stage) -> Result<Run<Stage>, RunError> {
        let opening = Opening {
            workflow: "workflow".to_owned(),
            repo: "4thlabs/flow".to_owned(),
            subject: "12".to_owned(),
            worktree: self.path("worktree"),
            language: "French".to_owned(),
        };

        Run::start(stage.clone(), self.0.path(), self.path("run"), opening).await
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
    Point::Finding {
        text: "x".to_owned(),
        id: "F1".to_owned(),
        severity: Severity::High,
        r#where: "a.rs:1".to_owned(),
        detail: None,
        again: None,
    }
}

fn question() -> Point {
    Point::Question {
        text: "Which one?".to_owned(),
        options: vec!["a".to_owned(), "b".to_owned()],
        detail: None,
    }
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

    run.report(report)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    sendable(run.advance())
        .await
        .unwrap_or_else(|error| panic!("{error}"));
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
        ["start 1 [4thlabs/flow #12 write] (Be brief.) Write 12 on issue-12."]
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

#[tokio::test]
async fn a_wrong_report_is_refused_and_given_again() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let report = place.report("write", Outcome::Done, vec![]);

    // The agent committed after it wrote its report.
    commit(&place.path("worktree"));

    let error = run.report(report).await.expect_err("an old head");

    assert!(matches!(error, RunError::Report(_)), "{error}");
    run.advance().await.expect("there is nothing to do");
    assert_eq!((run.state(), run.entries().len()), ("Write", 0));

    give(&mut run, &place, "write", Outcome::Done, vec![]).await;
    assert_eq!(run.state(), "Read");
}

#[tokio::test]
async fn one_report_is_taken_for_a_task() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let report = place.report("write", Outcome::Done, vec![]);

    run.report(report.clone()).await.expect("it is right");

    let error = run.report(report).await.expect_err("the second one");

    assert_eq!(
        error.to_string(),
        "the run is at work: no task waits for a report"
    );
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

    stage.crash(1);
    run.say("x").await.expect_err("nobody reads it");
    assert_eq!(run.entries().len(), 3);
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
    run.say("x").await.expect_err("it is paused");

    run.restart().await.expect("it restarts");
    assert_eq!(run.status(), &Status::Working);
    assert_eq!(
        stage.calls(),
        ["start 2 [4thlabs/flow #12 write] (Be brief.) Write 12 on issue-12."]
    );
    run.restart().await.expect_err("it is at work");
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

    run.report(place.report("write", Outcome::Done, vec![]))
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
    run.stop().await.expect("it stops");

    assert_eq!(stage.calls(), ["stop 2", "stop 1"]);
    assert_eq!(run.status(), &Status::Stopped);
    run.report(place.report("read", Outcome::Done, vec![]))
        .await
        .expect_err("it is stopped");
}

#[tokio::test]
async fn a_stopped_run_does_not_come_back() {
    let (place, stage) = (Place::new(), Stage::default());
    let mut run = place.start(&stage).await.expect("it starts");
    let report = place.report("write", Outcome::Done, vec![]);

    run.report(report).await.expect("it is right");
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
        subject: "12".to_owned(),
        worktree: relative("worktree"),
        language: "French".to_owned(),
    };
    let run = Run::start(stage.clone(), place.0.path(), relative("run"), opening).await;

    // The runner checks the paths that it gets.
    assert_eq!(run.expect("it starts").status(), &Status::Working);
}

#[tokio::test]
async fn runs_are_named_found_again_and_watched() {
    let (place, stage) = (Place::new(), Stage::default());
    let (workflows, folder) = (place.0.path(), place.path("runs"));
    let opening = |subject: &str| Opening {
        workflow: "workflow".to_owned(),
        repo: "4thlabs/flow".to_owned(),
        subject: subject.to_owned(),
        worktree: place.path("worktree"),
        language: "French".to_owned(),
    };
    let open = async || {
        let opened = Runs::open(stage.clone(), workflows, &folder).await;

        opened.expect("the folder")
    };
    let (runs, _) = open().await;

    assert_eq!(
        runs.start(opening("12")).await.expect("it starts"),
        "flow-12"
    );

    let error = runs.start(opening("13")).await.expect_err("one worktree");

    assert_eq!(
        error.to_string(),
        "the run flow-12 is in this worktree already"
    );

    let link = place.path("link");

    std::os::unix::fs::symlink(place.path("worktree"), &link).expect("a link");

    let linked = Opening {
        worktree: link,
        ..opening("13")
    };

    runs.start(linked).await.expect_err("the same by a link");

    // The same subject again, once the first run is over.
    runs.run("flow-12")
        .await
        .expect("it is there")
        .stop()
        .await
        .expect("it stops");
    assert_eq!(
        runs.start(opening("12")).await.expect("it starts"),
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
    let error = runs.start(wrong).await.expect_err("a path");

    assert_eq!(error.to_string(), "\"../workflow\" names no workflow");
    assert!(!folder.join("flow-14").exists());

    // flow stops, and sees that an agent ended meanwhile. A run that is broken does not keep the others from it.
    assert_eq!(
        runs.start(opening("15")).await.expect("it starts"),
        "flow-15"
    );
    drop(runs);
    fs::write(folder.join("flow-12/run.json"), "{").expect("it writes");
    stage.crash(3);

    let (runs, failures) = open().await;

    assert_eq!(runs.names(), ["flow-12-2", "flow-15"]);
    assert_eq!(failures[0].0, "flow-12");
    assert!(runs.watch().await.is_empty());
    assert_eq!(
        runs.run("flow-15").await.expect("it is there").status(),
        &paused("the agent of write ended with no report")
    );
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
