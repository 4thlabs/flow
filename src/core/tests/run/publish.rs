//! Goes through runs with a task that no agent does, with a made-up source control and a made-up forge.

use flow_core::Forge;
use flow_core::forge::{ForgeError, PullStatus};

use super::*;

#[path = "publish/tickets.rs"]
mod tickets;

/// A workflow that writes, publishes, and mends what is red.
const PUBLISHES: &str = r#"
description = "Writes, then publishes."
first = "Write"

[agents]
writer = { cli = "claude", model = "opus", effort = "high", stateless = false, system = ["rules.md"] }

[tasks]
write   = { prompt = "write.md", agent = "writer" }
publish = { forge = "publish.md" }
mend    = { prompt = "mend.md", agent = "writer" }

[state.Write]
do = "write"
next = [{ id = "W", to = "Publish" }]

[state.Publish]
do = "publish"
next = [
  { id = "P1", if = "report.outcome == 'failed'", to = "Mend" },
  { id = "P2", to = "End" },
]

[state.Mend]
do = "mend"
next = [{ id = "M", to = "Publish" }]

[state.End]

[points.finding]
about = "Something to fix."
keys = { text = "text: What is wrong.", id = "text: Its name." }
"#;

/// The link of each pull request of the made-up forge.
const LINK: &str = "https://forge.example/1";

/// A URL with a password, which nothing may tell.
const REMOTE: &str = "https://x:secret@forge.example/o/r.git";

const MINUTE: Duration = Duration::from_secs(60);

/// The longest that a test waits for what flow does on its own, in real time.
const PATIENCE: Duration = Duration::from_secs(20);

/// A source control and a forge, which answer as the test says.
#[derive(Debug, Clone)]
struct Outside {
    world: Arc<Mutex<World>>,
    /// It was asked something.
    asked: Arc<Notify>,
}

#[derive(Debug)]
struct World {
    /// What was asked since the last look.
    calls: Vec<String>,
    /// Whether there is something to push, the next time.
    is_ahead: bool,
    /// The worktree that the source control makes.
    worktree: Option<PathBuf>,
    /// What was asked of it for the worktrees, apart from `calls`.
    worktrees: Vec<String>,
    /// Why the source control refuses, or does not answer, until the test changes it.
    source: Option<SourceError>,
    /// Why the forge takes no pull request, until the test changes it.
    publish: Option<ForgeError>,
    status: Result<PullStatus, ForgeError>,
}

impl Outside {
    fn new() -> Self {
        let world = World {
            calls: Vec::new(),
            is_ahead: true,
            worktree: None,
            worktrees: Vec::new(),
            source: None,
            publish: None,
            status: Ok(PullStatus::Waiting),
        };

        Self {
            world: Arc::new(Mutex::new(world)),
            asked: Arc::default(),
        }
    }

    fn set(&self, change: impl FnOnce(&mut World)) {
        change(&mut self.world.lock().expect("the world"));
    }

    fn is(&self, status: PullStatus) {
        self.set(|world| world.status = Ok(status));
    }

    /// What was asked since the last time.
    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.world.lock().expect("the world").calls)
    }

    fn call(&self, call: String) {
        self.set(|world| world.calls.push(call));
        self.asked.notify_one();
    }

    /// Waits until `call` was asked, and forgets what was asked up to it, which it gives.
    async fn hears(&self, call: &str) -> Vec<String> {
        let heard = async {
            loop {
                let found = {
                    let mut world = self.world.lock().expect("the world");
                    let at = world.calls.iter().position(|heard| heard == call);

                    at.map(|at| world.calls.drain(..=at).collect())
                };

                if let Some(found) = found {
                    return found;
                }

                self.asked.notified().await;
            }
        };

        tokio::time::timeout(PATIENCE, heard)
            .await
            .unwrap_or_else(|_| panic!("nobody asked {call}"))
    }
}

impl SourceControl for Outside {
    async fn make_worktree(&self, repo: &str, name: &str) -> Result<PathBuf, SourceError> {
        let mut world = self.world.lock().expect("the world");

        world.worktrees.push(format!("make {repo} {name}"));
        Ok(world.worktree.clone().expect("the test gives one"))
    }

    async fn remove_worktree(&self, _: &Path) -> Result<(), SourceError> {
        self.set(|world| world.worktrees.push("remove".to_owned()));
        Ok(())
    }

    async fn changes(&self, worktree: &Path) -> Result<Changes, ChangesError> {
        Git::default().changes(worktree).await
    }

    async fn bring_up_to_date(&self, worktree: &Path) -> Result<UpToDate, SourceError> {
        assert!(worktree.is_absolute(), "{}", worktree.display());
        self.call("bring".to_owned());

        let mut world = self.world.lock().expect("the world");

        if let Some(error) = &world.source {
            return Err(error.clone());
        }

        Ok(UpToDate {
            remote: REMOTE.to_owned(),
            branch: "issue-12".to_owned(),
            base: "main".to_owned(),
            pushed: std::mem::take(&mut world.is_ahead),
        })
    }
}

impl Forge for Outside {
    async fn publish(
        &self,
        branch: &UpToDate,
        title: &str,
        description: &str,
    ) -> Result<String, ForgeError> {
        self.call(format!(
            "publish {}: {title:?} {description:?}",
            branch.branch
        ));

        match &self.world.lock().expect("the world").publish {
            Some(error) => Err(error.clone()),
            None => Ok(LINK.to_owned()),
        }
    }

    async fn status(&self, link: &str) -> Result<PullStatus, ForgeError> {
        assert_eq!(link, LINK);
        self.call("status".to_owned());
        self.world.lock().expect("the world").status.clone()
    }
}

type Published = Run<Stage, Outside, Outside>;

/// What the forge is asked to publish, by the text of the task.
const PUBLISH: &str = "publish issue-12: \"#12 on issue-12\" \"It is so.\\n\\nRead it.\"";

fn place() -> Place {
    let place = Place::new();

    for (file, text) in [
        ("workflow.toml", PUBLISHES),
        ("mend.md", "Mend: {{last.publish.summary}}"),
        (
            "publish.md",
            "{{run.subject}} on {{run.branch}}\n\n{{last.write.summary}}\n\nRead it.\n",
        ),
    ] {
        fs::write(place.path("workflow").join(file), text).expect("it writes");
    }

    place
}

fn ready() -> Status {
    Status::Ready {
        link: LINK.to_owned(),
    }
}

/// Starts the run of `place`.
async fn launched(place: &Place, stage: &Stage, outside: &Outside) -> Published {
    let run = Run::create_with(
        stage.runner(),
        outside.clone(),
        outside.clone(),
        place.0.path(),
        place.path("run"),
        place.opening(),
    );
    let mut run = run.await.unwrap_or_else(|error| panic!("{error}"));

    run.launch().await.unwrap_or_else(|error| panic!("{error}"));
    run
}

/// Opens the run of `place` again.
async fn reopened(place: &Place, stage: &Stage, outside: &Outside) -> Published {
    let run = Run::open_with(
        stage.runner(),
        outside.clone(),
        outside.clone(),
        place.0.path(),
        place.path("run"),
    );

    run.await.unwrap_or_else(|error| panic!("{error}"))
}

/// The agent at work does its task.
async fn done(run: &mut Published, place: &Place, task: &str) {
    let name = run.conversation().expect("an agent").to_owned();

    run.report(&name, place.report(task, Outcome::Done, vec![]))
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(run.turns().end(&name));
    sendable(run.advance())
        .await
        .unwrap_or_else(|error| panic!("{error}"));
}

async fn look(run: &mut Published) {
    sendable(run.look())
        .await
        .unwrap_or_else(|error| panic!("{error}"));
}

/// A run whose pull request was just opened.
async fn opened(place: &Place, stage: &Stage, outside: &Outside) -> Published {
    let mut run = launched(place, stage, outside).await;

    done(&mut run, place, "write").await;
    look(&mut run).await;
    assert_eq!(outside.calls(), ["bring", PUBLISH]);
    assert_eq!((run.state(), run.status()), ("Publish", &Status::Waiting));
    stage.calls();
    run
}

/// `time` passes at once. The clock is the real one the rest of the time, as git has a limit of time.
async fn pass(time: Duration) {
    tokio::time::pause();
    tokio::time::advance(time).await;
    tokio::time::resume();
}

/// The last entry of the journal: whom it is from, its task, its outcome and its summary.
fn last(run: &Published) -> (String, String, Outcome, String) {
    let entry = run.entries().pop().expect("an entry");
    let What::Report { report, answers } = entry.what else {
        panic!("{entry:?} is no report");
    };

    assert_eq!((report.points, answers), (vec![], None));
    (entry.from, report.task, report.outcome, report.summary)
}

fn from_flow(outcome: Outcome, summary: &str) -> (String, String, Outcome, String) {
    (
        "flow".to_owned(),
        "publish".to_owned(),
        outcome,
        summary.to_owned(),
    )
}

#[tokio::test]
async fn a_run_opens_a_pull_request_and_ends_when_it_is_merged() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let mut run = launched(&place, &stage, &outside).await;

    done(&mut run, &place, "write").await;
    // The agent that reported does not wait for the forge.
    assert_eq!((run.state(), run.status()), ("Publish", &Status::Waiting));
    assert_eq!(outside.calls(), Vec::<String>::new());
    assert!(!run.status().takes_place());
    assert_eq!(*run.at_work().borrow(), None);

    look(&mut run).await;
    assert_eq!(outside.calls(), ["bring", PUBLISH]);

    // What it says of a branch just pushed may be of the one before: only the next look reads it.
    outside.is(PullStatus::Ready);
    assert_eq!(*run.status(), Status::Waiting);
    look(&mut run).await;
    assert_eq!(outside.calls(), ["status", "bring"]);
    assert_eq!(*run.status(), ready());

    outside.is(PullStatus::Merged);
    stage.calls();
    look(&mut run).await;
    // Nothing of a branch that is merged is pushed.
    assert_eq!(outside.calls(), ["status"]);
    assert_eq!((run.state(), run.status()), ("End", &Status::Ended));
    assert_eq!(
        last(&run),
        from_flow(Outcome::Done, &format!("It is merged: {LINK}"))
    );
    assert_eq!(stage.calls(), ["stop 1"]);

    // No file of the run has the URL of the remote.
    for file in ["run.json", "journal.jsonl"] {
        let text = fs::read_to_string(place.path("run").join(file)).expect("it is there");

        assert!(!text.contains("secret"), "{text}");
    }
}

#[tokio::test]
async fn a_red_pull_request_is_mended_then_merged() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let mut run = opened(&place, &stage, &outside).await;

    outside.is(PullStatus::Red("the build failed".to_owned()));
    look(&mut run).await;
    assert_eq!(last(&run), from_flow(Outcome::Failed, "the build failed"));
    // It had no place: its next agent takes one in the queue.
    assert_eq!((run.state(), run.status()), ("Mend", &Status::Queued));
    assert_eq!(stage.calls(), Vec::<String>::new());

    run.launch().await.expect("it starts");
    assert_eq!(stage.calls(), ["send 1 Mend: the build failed"]);

    done(&mut run, &place, "mend").await;
    assert_eq!((run.state(), run.status()), ("Publish", &Status::Waiting));
    outside.calls();
    // The red of before is not read again: the pull request is found open, with its new text.
    look(&mut run).await;
    assert_eq!(outside.calls(), ["bring", PUBLISH]);
    assert_eq!(*run.status(), Status::Waiting);

    outside.is(PullStatus::Merged);
    look(&mut run).await;
    assert_eq!(*run.status(), Status::Ended);
}

#[tokio::test]
async fn what_git_refuses_is_red_before_any_pull_request() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let mut run = launched(&place, &stage, &outside).await;

    outside.set(|world| world.source = Some(SourceError::Refused("a conflict".to_owned())));
    done(&mut run, &place, "write").await;
    look(&mut run).await;
    assert_eq!(outside.calls(), ["bring"]);
    assert_eq!(last(&run), from_flow(Outcome::Failed, "a conflict"));
    assert_eq!((run.state(), run.status()), ("Mend", &Status::Queued));
}

#[tokio::test]
async fn a_pull_request_that_is_closed_stops_the_run() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let mut run = opened(&place, &stage, &outside).await;

    outside.is(PullStatus::Closed);
    look(&mut run).await;
    assert_eq!(outside.calls(), ["status"]);
    assert_eq!((run.state(), run.status()), ("Publish", &Status::Stopped));
    assert_eq!(stage.calls(), ["stop 1"]);
}

#[tokio::test]
async fn with_no_check_for_5_minutes_there_is_none() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let mut run = opened(&place, &stage, &outside).await;

    outside.is(PullStatus::NoCheck);
    pass(MINUTE * 4).await;
    look(&mut run).await;
    assert_eq!(*run.status(), Status::Waiting);

    pass(MINUTE).await;
    look(&mut run).await;
    assert_eq!(*run.status(), ready());
    look(&mut run).await;
    assert_eq!(*run.status(), ready());

    // A push may bring a check.
    outside.set(|world| world.is_ahead = true);
    look(&mut run).await;
    assert_eq!(*run.status(), Status::Waiting);
    pass(MINUTE).await;
    look(&mut run).await;
    assert_eq!(*run.status(), Status::Waiting);
    pass(MINUTE * 4).await;
    look(&mut run).await;
    assert_eq!(*run.status(), ready());
}

#[tokio::test]
async fn no_answer_is_tried_again_for_an_hour() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let mut run = opened(&place, &stage, &outside).await;
    let silent = || Some(SourceError::NoAnswer("no route".to_owned()));

    outside.is(PullStatus::Ready);
    outside.set(|world| world.source = silent());
    pass(MINUTE * 59).await;
    look(&mut run).await;
    assert_eq!(*run.status(), Status::Waiting);

    // An answer begins the hour again.
    outside.set(|world| world.source = None);
    look(&mut run).await;
    assert_eq!(*run.status(), ready());
    outside.set(|world| world.status = Err(ForgeError::NoAnswer("it is down".to_owned())));
    pass(MINUTE * 59).await;
    look(&mut run).await;
    assert_eq!(*run.status(), ready());

    // The forge answers, and not the remote: the rights to push may be gone, and the user must know.
    outside.is(PullStatus::Ready);
    outside.set(|world| world.source = silent());
    pass(MINUTE).await;
    look(&mut run).await;
    assert_eq!(*run.status(), paused("no answer for an hour: no route"));

    outside.set(|world| world.source = None);
    outside.calls();
    run.restart().await.expect("it restarts");
    assert_eq!(*run.status(), Status::Waiting);
    look(&mut run).await;
    assert_eq!(outside.calls(), ["status", "bring", PUBLISH]);
    assert_eq!(*run.status(), ready());
}

#[tokio::test]
async fn what_the_forge_refuses_pauses_the_run() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let mut run = launched(&place, &stage, &outside).await;

    outside.set(|world| world.publish = Some(ForgeError::Refused("no token".to_owned())));
    done(&mut run, &place, "write").await;
    look(&mut run).await;
    assert_eq!(*run.status(), paused("no token"));
    run.say("go on").await.expect_err("no agent is there");

    outside.set(|world| world.publish = None);
    outside.calls();
    run.restart().await.expect("it restarts");
    look(&mut run).await;
    // The branch was pushed before the refusal, and the pull request is new all the same.
    assert_eq!(outside.calls(), ["bring", PUBLISH]);
    assert_eq!(*run.status(), Status::Waiting);

    // Nobody can title it in place of the workflow.
    fs::write(place.path("workflow/publish.md"), "\n{{run.subject}}").expect("it writes");
    drop(run);

    let mut run = reopened(&place, &stage, &outside).await;

    look(&mut run).await;
    assert_eq!(
        *run.status(),
        paused("the text of publish has no title: its first line is empty")
    );
}

#[tokio::test]
async fn a_merge_made_while_flow_was_away_is_seen_first() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let mut run = opened(&place, &stage, &outside).await;

    outside.is(PullStatus::Ready);
    look(&mut run).await;
    assert_eq!(*run.status(), ready());
    outside.calls();
    drop(run);

    // The checks are to be read again, and the pull request takes the text as it is now.
    let mut run = reopened(&place, &stage, &outside).await;

    assert_eq!(*run.status(), Status::Waiting);
    look(&mut run).await;
    assert_eq!(outside.calls(), ["status", "bring", PUBLISH]);
    assert_eq!(*run.status(), ready());
    drop(run);

    // The user merged it, and removed the worktree.
    outside.is(PullStatus::Merged);
    fs::remove_dir_all(place.path("worktree")).expect("it is removed");

    let mut run = reopened(&place, &stage, &outside).await;

    look(&mut run).await;
    assert_eq!(outside.calls(), ["status"]);
    assert_eq!(*run.status(), Status::Ended);
}

#[tokio::test]
async fn a_report_of_flow_is_acted_on_after_a_stop() {
    for (outcome, expected) in [
        ("failed", ("Mend", Status::Queued)),
        ("done", ("End", Status::Ended)),
    ] {
        let (place, stage, outside) = (place(), Stage::default(), Outside::new());
        let run = opened(&place, &stage, &outside).await;
        let file = place.path("run").join("journal.jsonl");

        drop(run);

        let mut journal = fs::read_to_string(&file).expect("it is there");

        journal.push_str(&format!(
            r#"{{"n":2,"from":"flow","report":{{"task":"publish","outcome":"{outcome}","head":"a","summary":"x","points":[]}}}}"#
        ));
        journal.push('\n');
        fs::write(&file, journal).expect("it writes");

        let mut run = reopened(&place, &stage, &outside).await;

        run.advance().await.expect("it goes on");
        assert_eq!((run.state(), run.status().clone()), expected);
        assert_eq!(outside.calls(), Vec::<String>::new());
    }
}

#[tokio::test]
async fn the_user_sends_a_run_that_waits_elsewhere() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let mut run = opened(&place, &stage, &outside).await;

    outside.is(PullStatus::Ready);
    look(&mut run).await;
    outside.calls();

    run.say("go on").await.expect_err("no agent is there");
    run.restart().await.expect_err("it is not paused");

    // The agent reads their words, and not that the pull request led it there.
    run.restart_at("Mend", "Rename it.").await.expect("it goes");
    assert_eq!((run.state(), run.status()), ("Mend", &Status::Working));

    let calls = stage.calls();

    assert!(calls[0].starts_with("send 1 Mend:"), "{calls:?}");
    assert!(calls[0].contains("They said: Rename it."), "{calls:?}");

    // At the state again, the run finds its pull request by its branch.
    run.restart_at("Publish", "").await.expect("it goes");
    assert_eq!(*run.status(), Status::Waiting);
    look(&mut run).await;
    assert_eq!(outside.calls(), ["bring", PUBLISH]);

    // After a red report, the words of a user who sent the run to the state are past.
    outside.is(PullStatus::Red("the build failed".to_owned()));
    look(&mut run).await;
    stage.calls();
    run.launch().await.expect("it starts");
    assert_eq!(
        stage.calls(),
        ["resume 2 [4thlabs/flow #12 mend] (Be brief.) Mend: the build failed"]
    );

    run.restart_at("Publish", "").await.expect("it goes");
    run.stop().await.expect("it stops");
    assert_eq!(*run.status(), Status::Stopped);
    outside.calls();
    look(&mut run).await;
    assert_eq!(outside.calls(), Vec::<String>::new());
}

#[tokio::test]
async fn a_run_may_begin_with_a_task_with_no_agent() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());

    fs::write(
        place.path("workflow/workflow.toml"),
        PUBLISHES.replace("first = \"Write\"", "first = \"Publish\""),
    )
    .expect("it writes");
    outside.set(|world| world.worktree = Some(place.path("worktree")));

    let opening = Opening {
        worktree: None,
        ..place.opening()
    };
    let run = Run::create_with(
        stage.runner(),
        outside.clone(),
        outside.clone(),
        place.0.path(),
        place.path("run"),
        opening,
    );
    let mut run = run.await.unwrap_or_else(|error| panic!("{error}"));

    run.launch().await.expect("it starts");
    outside.set(|world| assert_eq!(world.worktrees, ["make 4thlabs/flow run"]));
    assert_eq!(stage.calls(), Vec::<String>::new());
    assert_eq!(*run.status(), Status::Waiting);
    look(&mut run).await;
    assert_eq!(outside.calls()[0], "bring");
}

/// The workflow is read again when flow starts: who does the task of the state may not be who did it.
#[tokio::test]
async fn a_task_that_changes_hands_pauses_the_run() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let run = opened(&place, &stage, &outside).await;
    let (workflow, why) = (
        place.path("workflow/workflow.toml"),
        "the workflow changed who does the task of Publish: restart it",
    );

    fs::write(
        &workflow,
        PUBLISHES.replace(
            r#"{ forge = "publish.md" }"#,
            r#"{ prompt = "publish.md", agent = "writer" }"#,
        ),
    )
    .expect("it writes");
    drop(run);

    let mut run = reopened(&place, &stage, &outside).await;

    look(&mut run).await;
    assert_eq!(*run.status(), paused(why));
    run.restart().await.expect("it restarts");
    assert_eq!(*run.status(), Status::Working);

    fs::write(&workflow, PUBLISHES).expect("it writes");
    drop(run);

    let mut run = reopened(&place, &stage, &outside).await;

    look(&mut run).await;
    assert_eq!(*run.status(), paused(why));
    assert_eq!(stage.there().len(), 1, "the agent is still at work");
    run.restart().await.expect("it restarts");
    assert_eq!(*run.status(), Status::Waiting);
    assert_eq!(stage.there(), Vec::<u32>::new());
}

/// Else it would write in the worktree that flow rebases.
#[tokio::test]
async fn an_agent_whose_task_flow_took_is_stopped_when_the_user_sends_the_run_to_a_state() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let workflow = place.path("workflow/workflow.toml");
    let by_an_agent = PUBLISHES.replace(
        r#"{ forge = "publish.md" }"#,
        r#"{ prompt = "publish.md", agent = "writer" }"#,
    );

    fs::write(&workflow, by_an_agent).expect("it writes");

    let mut run = launched(&place, &stage, &outside).await;

    done(&mut run, &place, "write").await;
    assert_eq!((run.state(), run.status()), ("Publish", &Status::Working));
    fs::write(&workflow, PUBLISHES).expect("it writes");
    drop(run);

    let mut run = reopened(&place, &stage, &outside).await;

    look(&mut run).await;
    assert!(
        matches!(run.status(), Status::Paused { .. }),
        "{}",
        run.status()
    );
    assert_eq!(stage.there().len(), 1, "the agent is still at work");
    run.restart_at("Publish", "").await.expect("it goes on");
    assert_eq!(*run.status(), Status::Waiting);
    assert_eq!(stage.there(), Vec::<u32>::new());
}

#[tokio::test]
async fn a_run_with_agents_only_asks_nothing_of_a_forge() {
    let (place, stage, outside) = (Place::new(), Stage::default(), Outside::new());
    let mut run = launched(&place, &stage, &outside).await;

    done(&mut run, &place, "write").await;
    look(&mut run).await;
    done(&mut run, &place, "read").await;
    assert_eq!(*run.status(), Status::Ended);
    look(&mut run).await;
    assert_eq!(outside.calls(), Vec::<String>::new());
}

/// A run that flow kept before it had tasks with no agent, `before.json` and `before.jsonl` as it wrote them: it opens,
/// and goes on.
#[tokio::test]
async fn a_run_written_before_goes_on() {
    let (place, stage) = (Place::new(), Stage::default());
    let root = place.0.path().display().to_string();
    let run = place.path("run");

    fs::create_dir(&run).expect("a folder");
    fs::write(
        run.join("run.json"),
        include_str!("before.json").replace("ROOT", &root),
    )
    .expect("it writes");
    fs::write(run.join("journal.jsonl"), include_str!("before.jsonl")).expect("it writes");

    {
        let mut scene = stage.scene.lock().expect("the scene");

        scene.started = 2;
        scene.there.insert(1);
    }

    let mut run = place.reopen(&stage).await;

    assert_eq!((run.state(), run.status()), ("Mend", &Status::Working));
    assert_eq!(run.entries().len(), 2);
    give(&mut run, &place, "mend", Outcome::Done, vec![]).await;
    assert_eq!((run.state(), run.status()), ("Read", &Status::Working));
    assert_eq!(stage.calls(), ["start 3 [4thlabs/flow #12 read] Read."]);
    give(&mut run, &place, "read", Outcome::Done, vec![]).await;
    assert_eq!(*run.status(), Status::Ended);
}

type PublishedRuns = Runs<Stage, Outside, Outside>;

async fn runs(
    place: &Place,
    stage: &Stage,
    outside: &Outside,
    news: UnboundedSender<News>,
    parallel: u32,
) -> PublishedRuns {
    let folder = place.path("runs");
    let runs = Runs::open_with(
        stage.runner(),
        outside.clone(),
        outside.clone(),
        place.0.path(),
        &folder,
        news,
        parallel,
    );

    runs.await.expect("the folder").0
}

/// Waits until the run `name` is `status`, and no longer busy.
async fn becomes(runs: &PublishedRuns, name: &str, status: &Status) {
    let mut changes = runs.changes();
    let came = async {
        while runs.detail(name).expect("it is there").run.status != *status {
            changes.recv().await.expect("a change");
        }
    };

    tokio::time::timeout(PATIENCE, came)
        .await
        .unwrap_or_else(|_| panic!("{name} is {}", runs.detail(name).expect("it").run.status));
    drop(runs.run(name).await);
}

/// The agent of the run `name` does its task.
async fn act(runs: &PublishedRuns, place: &Place, name: &str, task: &str) {
    let mut run = runs.run(name).await.expect("it is there");

    done(&mut run, place, task).await;
}

#[tokio::test]
async fn a_run_that_is_ready_is_told_once() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let (tell, mut news) = unbounded_channel();
    let runs = runs(&place, &stage, &outside, tell, 9).await;
    let (name, held) = runs.queue(place.opening()).await.expect("it is queued");

    drop(held);
    runs.launch().await;
    outside.is(PullStatus::Ready);
    act(&runs, &place, &name, "write").await;

    // The first look is at once, and the next one a minute later.
    outside.hears(PUBLISH).await;
    becomes(&runs, &name, &Status::Waiting).await;
    assert!(runs.waiting().await.is_empty());
    pass(MINUTE).await;
    outside.hears("status").await;
    becomes(&runs, &name, &ready()).await;

    let told = news.recv().await.expect("it is ready");
    let text = told.to_string();

    assert_eq!(told.status, ready());
    assert!(
        text.starts_with(&format!(
            "flow-12 (4thlabs/flow #12) is ready to be merged: {LINK}\n"
        )),
        "{text}"
    );
    assert!(text.contains("`runs_restart` with a state"), "{text}");
    assert_eq!(runs.waiting().await, std::slice::from_ref(&told));

    // 5 minutes later the base moved, and a minute after it is ready again.
    outside.calls();
    outside.set(|world| world.is_ahead = true);
    pass(MINUTE * 4).await;
    assert_eq!(outside.calls(), Vec::<String>::new());
    pass(MINUTE).await;
    outside.hears("bring").await;
    becomes(&runs, &name, &Status::Waiting).await;
    pass(MINUTE).await;
    outside.hears("bring").await;
    becomes(&runs, &name, &ready()).await;
    // Who joins is told each time.
    assert_eq!(runs.waiting().await, [told]);

    outside.is(PullStatus::Merged);
    pass(MINUTE * 5).await;
    becomes(&runs, &name, &Status::Ended).await;
    assert_eq!(news.recv().await.expect("the end").status, Status::Ended);
    news.try_recv().expect_err("it was told once");
}

/// The last that the user heard is that it is paused.
#[tokio::test]
async fn a_run_that_is_ready_after_a_pause_is_told_again() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let (tell, mut news) = unbounded_channel();
    let runs = runs(&place, &stage, &outside, tell, 9).await;
    let (name, held) = runs.queue(place.opening()).await.expect("it is queued");

    drop(held);
    runs.launch().await;
    outside.is(PullStatus::Ready);
    act(&runs, &place, &name, "write").await;
    outside.hears(PUBLISH).await;
    becomes(&runs, &name, &Status::Waiting).await;
    pass(MINUTE).await;
    becomes(&runs, &name, &ready()).await;
    assert_eq!(news.recv().await.expect("it is ready").status, ready());

    outside.set(|world| world.status = Err(ForgeError::Refused("no token".to_owned())));
    pass(MINUTE * 5).await;
    becomes(&runs, &name, &paused("no token")).await;
    assert_eq!(
        news.recv().await.expect("a pause").status,
        paused("no token")
    );

    outside.is(PullStatus::Ready);
    drop(
        runs.restart(&name, None, None)
            .await
            .expect("it is there")
            .expect("it restarts"),
    );
    becomes(&runs, &name, &ready()).await;

    let told = tokio::time::timeout(PATIENCE, news.recv()).await;

    assert_eq!(
        told.expect("it is told").expect("it is ready").status,
        ready()
    );
}

#[tokio::test]
async fn a_run_that_waits_leaves_its_place_and_goes_back_to_the_queue() {
    let (place, stage, outside) = (place(), Stage::default(), Outside::new());
    let runs = Arc::new(runs(&place, &stage, &outside, nobody(), 1).await);
    let queue = Arc::clone(&runs);
    let serves = tokio::spawn(async move { queue.serve().await });

    outside.set(|world| world.worktree = Some(place.path("worktree")));

    for subject in ["1", "2", "3"] {
        let opening = Opening {
            subject: subject.parse().expect("a subject"),
            worktree: None,
            ..place.opening()
        };

        runs.queue(opening).await.expect("it is in the queue");
    }

    becomes(&runs, "flow-1", &Status::Working).await;
    act(&runs, &place, "flow-1", "write").await;
    outside.hears("bring").await;
    becomes(&runs, "flow-2", &Status::Working).await;

    // Red, it goes before the run that came after it, and waits for a place as that one does.
    outside.is(PullStatus::Red("the build failed".to_owned()));
    drop(runs.run("flow-1").await);
    pass(MINUTE).await;
    becomes(&runs, "flow-1", &Status::Queued).await;
    becomes(&runs, "flow-2", &Status::Working).await;
    becomes(&runs, "flow-3", &Status::Queued).await;

    runs.run("flow-2")
        .await
        .expect("it is there")
        .stop()
        .await
        .expect("it stops");
    becomes(&runs, "flow-1", &Status::Working).await;
    assert_eq!(runs.run("flow-1").await.expect("it").state(), "Mend");
    becomes(&runs, "flow-3", &Status::Queued).await;
    serves.abort();
}
