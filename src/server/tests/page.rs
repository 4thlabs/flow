//! The UI as a page of the program: nsh's headless engine opens it at the address of a flow that runs with a made-up
//! `orca`, and the test types the token in it, as the user would.

use std::fs;
use std::time::Duration;

use flow_api::{ApiClient, Colour, NewRun, Runs as _};
use nsh_engine::geometry::{point, px, size};
use nsh_engine::{EngineConfig, Idiom, Root};
use nsh_testing::{DialogAnswer, Headless};
use serde_json::{Value, json};
use tokio::runtime::Runtime;

use place::{Caller, Flow, Place};

#[expect(
    dead_code,
    reason = "the page calls flow as the UI does, not its tools"
)]
mod place;

/// The longest that a page waits for what flow does: a start of the page that has to call flow again waits a second.
const WAIT: Duration = Duration::from_secs(10);

/// A flow, on a runtime of its own that lives as long as the test, as the page runs on nsh's engine.
struct Served {
    runtime: Runtime,
    place: Place,
    flow: Flow,
    ui: ApiClient,
}

impl Served {
    /// A flow where no run takes a place: a run stays in the queue, and no agent starts.
    fn start() -> Self {
        Self::start_with(|_| {})
    }

    /// The same, in a place that `prepare` changes first.
    fn start_with(prepare: impl FnOnce(&Place)) -> Self {
        let runtime = Runtime::new().expect("a tokio runtime starts");
        let place = Place::new();

        prepare(&place);

        let flow = runtime.block_on(place.serve());
        let ui = flow.ui(&flow.token);

        runtime
            .block_on(async { ui.runs().set_parallel(Some(0)).await })
            .expect("it takes no place");
        Self {
            runtime,
            place,
            flow,
            ui,
        }
    }

    /// A flow where one run takes a place, with `flow-12` at work, its agent at the task `write`.
    fn working() -> Self {
        Self::working_with(|_| {})
    }

    /// The same, in a place that `prepare` changes first.
    fn working_with(prepare: impl FnOnce(&Place)) -> Self {
        let served = Self::start_with(prepare);

        served
            .runtime
            .block_on(async { served.ui.runs().set_parallel(Some(1)).await })
            .expect("it takes a place");
        served.queue(12);
        served
    }

    /// The agent of `flow-12`, at the task `write`, asks the user `points`, with `summary`, then ends its turn to wait
    /// for the answer: flow gives it the answer only then.
    fn ask(&self, summary: &str, points: Value) {
        let mut report = self.place.report("write", "needs_decision", points);

        report["body"]["summary"] = json!(summary);

        let agent = Caller::Agent(Some(("flow-12", "1-write")));
        let over = json!({
            "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "I asked.",
            "background_tasks": [], "session_crons": [],
        });

        self.runtime.block_on(async {
            self.flow
                .call(agent, "task_report", report)
                .await
                .expect("it asks");
            assert_eq!(self.flow.turn("flow-12", "1-write", over).await.0, 200);
        });
    }

    /// The user answers the agent of `flow-12` with `words`, as the page would.
    fn answer(&self, words: &str) {
        self.runtime
            .block_on(async {
                self.ui
                    .runs()
                    .say("flow-12".to_owned(), words.to_owned())
                    .await
            })
            .expect("it is answered");
    }

    /// The agent of `flow-12`, at the task `write`, is cut by a limit: the run is paused.
    fn cut(&self) {
        let cut = json!({
            "hook_event_name": "StopFailure", "error": "rate_limit", "error_details": "429 Too Many Requests",
        });

        let (status, _) = self
            .runtime
            .block_on(self.flow.turn("flow-12", "1-write", cut));

        assert_eq!(status, 200);
    }

    /// What the made-up `orca` was asked to do in the worktree of the run, such as the words sent to its agent.
    fn calls(&self) -> String {
        fs::read_to_string(self.place.path("worktree/calls")).expect("the calls of orca")
    }

    /// How many terminals the made-up `orca` was asked to create in the worktree of the run.
    fn created(&self) -> usize {
        let calls = self.calls();

        calls.lines().filter(|line| *line == "create").count()
    }

    /// The first line of the last entry of the journal of `flow-12`.
    fn last_said(&self) -> String {
        let part = self
            .runtime
            .block_on(async {
                self.ui
                    .runs()
                    .journal("flow-12".to_owned(), None, None, Vec::new())
                    .await
            })
            .expect("its journal");

        part.index
            .last()
            .map(|line| line.first.clone())
            .unwrap_or_default()
    }

    /// Puts the run `flow-<n>` in the queue.
    fn queue(&self, n: u32) {
        let run = self.place.new_run(n);

        self.runtime
            .block_on(async { self.ui.runs().start(run).await })
            .expect("it is queued");
    }

    /// The page at the address of flow, before it has a token, in a browser of a desktop 1440 wide, where every column
    /// shows: the headless engine is a phone by default.
    fn open(&self) -> Headless {
        let mut config = EngineConfig::new(Root::of::<flow_ui::App>());

        config.environment.idiom = Idiom::Desktop;
        config.viewport = size(px(1440.0), px(960.0));

        let mut page = Headless::start_at_page(config, &format!("{}/", self.flow.url))
            .expect("the page starts");

        page.wait_for("label:The token")
            .expect("it asks for the token");
        page
    }
}

/// Types `token` in the page, and gives it.
fn give(page: &mut Headless, token: &str) -> Result<(), String> {
    page.type_text("label:The token", token)?;
    page.press("text:Give the token")
}

/// Waits until a text of the page starts with `start`.
fn says(page: &mut Headless, start: &str) -> Result<(), String> {
    page.wait_until(start, WAIT, |screen| {
        screen.texts().iter().any(|text| text.starts_with(start))
    })
}

/// Waits until the page is live, as its side bar says: it has read the runs, and follows their changes.
fn live(page: &mut Headless) -> Result<(), String> {
    page.wait_until("the page is live", WAIT, |screen| screen.shows("Live"))
}

#[test]
fn the_page_takes_the_token_and_shows_the_runs() -> Result<(), String> {
    let served = Served::start();

    served.queue(12);

    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.wait_for("label:flow-12, In the queue")?;
    // The run was put in the queue just now: its row says so beside its name.
    page.wait_until("the age of the run", WAIT, |screen| {
        let texts = screen.texts();
        let name = texts.iter().position(|text| *text == "flow-12");

        name.is_some_and(|at| texts.get(at + 1) == Some(&"now"))
    })
}

#[test]
fn a_change_of_flow_shows_live() -> Result<(), String> {
    let served = Served::start();
    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;

    served.queue(12);
    page.wait_for("label:flow-12, In the queue")?;

    served
        .runtime
        .block_on(async { served.ui.runs().stop("flow-12".to_owned()).await })
        .map_err(|error| error.to_string())?;
    page.wait_for("label:flow-12, Stopped")?;

    // A run is put in place, in the order of the names, as flow gives them.
    served.queue(11);
    page.wait_for("label:flow-11, In the queue")?;

    let texts = page.screen().texts();
    let at = |name: &str| texts.iter().position(|text| *text == name);

    assert!(at("flow-11") < at("flow-12"), "{texts:?}");

    // A run cleaned is no longer in flow: it leaves the page.
    served
        .runtime
        .block_on(async { served.ui.runs().clean("flow-12".to_owned()).await })
        .map_err(|error| error.to_string())?;
    // A label is matched whole: the name is looked for among the texts.
    page.wait_until("the row of flow-12 gone", WAIT, |screen| {
        !screen.texts().contains(&"flow-12")
    })?;
    page.wait_for("label:flow-11, In the queue")
}

#[test]
fn an_open_run_shows_the_map_of_its_workflow() -> Result<(), String> {
    let served = Served::start();

    served.queue(12);

    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("label:flow-12, In the queue")?;

    for state in ["Write", "Read", "End"] {
        page.wait_for(&format!("id:map >> text:/^{state}$/"))?;
    }

    Ok(())
}

#[test]
fn the_map_reads_the_file_of_its_workflow_again_once_it_cannot_show_a_run() -> Result<(), String> {
    let served = Served::start_with(|place| {
        for worktree in ["thirteen", "fourteen"] {
            fs::create_dir(place.path(worktree)).expect("a folder");
            place.repository(worktree);
        }
    });
    // A run in a worktree of its own, as flow takes one run in each.
    let queue_in = |n: u32, worktree: &str| {
        let run = NewRun {
            worktree: Some(served.place.path(worktree).display().to_string()),
            ..served.place.new_run(n)
        };

        served
            .runtime
            .block_on(async { served.ui.runs().start(run).await })
            .map_err(|error| error.to_string())
    };

    served.queue(12);

    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("label:flow-12, In the queue")?;
    page.wait_for("id:map >> text:/^Read$/")?;

    // A run put in the queue reads the file as it is now; the map still has the workflow as it was.
    let file = served.place.path("workflows/small/workflow.toml");
    let text = fs::read_to_string(&file).map_err(|error| error.to_string())?;

    fs::write(&file, text.replace("Read", "Check")).map_err(|error| error.to_string())?;
    queue_in(13, "thirteen")?;
    queue_in(14, "fourteen")?;

    // The stream is read in order: once flow-14 shows, the change of flow-13, which starts at a state that the map
    // has, is read, and read no workflow.
    page.wait_for("label:flow-14, In the queue")?;
    assert!(page.shows("Read"), "the workflow was read again");
    assert!(!page.shows("Check"), "the workflow was read again");

    let run = served
        .runtime
        .block_on(async {
            served
                .ui
                .runs()
                .restart("flow-13".to_owned(), Some("Check".to_owned()), None)
                .await
        })
        .map_err(|error| error.to_string())?;

    assert_eq!(run.state, "Check");
    page.wait_for("id:map >> text:/^Check$/")?;

    assert!(!page.shows("Read"));
    Ok(())
}

#[test]
fn a_wrong_token_is_refused_and_another_is_given() -> Result<(), String> {
    let served = Served::start();

    served.queue(12);

    let mut page = served.open();

    // The client would not send it.
    give(&mut page, "not the token")?;
    says(&mut page, "This is not a token: a token is letters, digits")?;

    give(&mut page, "nottheone")?;
    says(
        &mut page,
        "flow refused the token: 401 Unauthorized: this is not the token",
    )?;

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.wait_for("label:flow-12, In the queue")?;
    page.wait_for_gone("text:refused the token", WAIT)
}

/// Commits the file `name` of the worktree of the place, with `text` in it.
fn commit_file(place: &Place, name: &str, text: &str) {
    let git = |args: &[&str]| place.git_in("worktree", args);

    fs::write(place.path("worktree").join(name), text).expect("it writes");
    git(&["add", name]);
    git(&[
        "-c",
        "user.name=x",
        "-c",
        "user.email=x@example.com",
        "commit",
        "--quiet",
        "--message=a file",
    ]);
}

/// The tab of the changes of the open run reads them from git, in its worktree, against main, and again at a change of
/// the run. Another run, whose branch changes the same files, opens at its first one, and a run with no worktree says
/// why it has none.
#[test]
fn the_tab_of_the_changes_shows_what_the_branch_changes() -> Result<(), String> {
    let served = Served::start_with(|place| {
        place.git_in(
            "worktree",
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
        );
        commit_file(place, "added.rs", "fn added() {}\n");
        fs::write(place.path("worktree/notes.md"), "notes\n").expect("it writes");

        let other = place.path("other").display().to_string();

        place.git_in(
            "worktree",
            &["worktree", "add", "--quiet", "-b", "other", &other],
        );
    });
    let (mut elsewhere, mut beside) = (served.place.new_run(13), served.place.new_run(14));

    elsewhere.worktree = None;
    beside.worktree = Some(served.place.path("other").display().to_string());
    served.queue(12);

    for run in [elsewhere, beside] {
        served
            .runtime
            .block_on(async { served.ui.runs().start(run).await })
            .map_err(|error| error.to_string())?;
    }

    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("label:flow-12, In the queue")?;
    page.press("role:tab[Changes]")?;
    page.wait_for("text:fn added() {}")?;
    page.wait_for("label:added.rs")?;
    page.wait_for("text:notes.md")?;

    // The tab is as wide as its column, and both its panes reach the bottom of the window.
    for (pane, left) in [
        ("id:changes", 524.0),
        ("id:files", 524.0),
        ("id:file", 744.0),
    ] {
        let at = page.screen().layout(pane)?.ok_or(pane)?.bounds;

        assert!((at.origin.x.0 - left).abs() < 2.0, "{pane}: {at:?}");
        assert_eq!(at.origin.y.0 + at.size.height.0, 960.0, "{pane}: {at:?}");
    }

    // A commit changes nothing that flow tells; the stop of the run does, and the tab reads the changes again.
    commit_file(&served.place, "second.rs", "fn second() {}\n");
    served
        .place
        .git_in("other", &["merge", "--quiet", "--ff-only", "issue-12"]);
    served
        .runtime
        .block_on(async { served.ui.runs().stop("flow-12".to_owned()).await })
        .map_err(|error| error.to_string())?;
    page.wait_for("label:flow-12, Stopped")?;
    page.wait_for("label:second.rs")?;
    page.press("label:second.rs")?;
    page.wait_for("text:fn second() {}")?;

    // The same files, in another run: it opens at its first one.
    page.press("label:flow-14, In the queue")?;
    page.wait_for("text:fn added() {}")?;
    assert!(!page.shows("fn second() {}"));

    page.press("label:flow-13, In the queue")?;
    says(&mut page, "409 Conflict: the run has no worktree")
}

/// A commit while the user reads a long patch, halfway down, leaves it open, at its place. A read that fails says why
/// above what the last one gave, and the next one that works takes the reason away.
#[test]
fn a_patch_that_the_user_reads_stays_at_its_place_as_the_changes_are_read_again()
-> Result<(), String> {
    let served = Served::start_with(|place| {
        place.git_in(
            "worktree",
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
        );

        let lines: String = (1..=600).map(|n| format!("line {n}\n")).collect();

        commit_file(place, "long.txt", &lines);
    });
    // Where the top of a line in the middle of the patch is in the window.
    let top = |page: &Headless| -> Result<f32, String> {
        let layout = page.screen().layout("text:line 300")?;

        Ok(layout.ok_or("no line 300")?.bounds.origin.y.0)
    };
    let main = "refs/remotes/origin/main";

    served.queue(12);

    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("label:flow-12, In the queue")?;
    page.press("role:tab[Changes]")?;
    page.wait_for("text:+600: press to show it.")?;
    page.press("text:+600: press to show it.")?;
    page.wait_for("text:line 1")?;
    page.wheel("id:patch", point(px(0.0), px(5_800.0)))?;
    page.wait_for("text:line 300")?;

    let before = top(&page)?;

    // A new file, the first one of the list. flow tells the start of the run, and the tab reads the changes again.
    commit_file(&served.place, "a first one.txt", "first\n");
    served
        .runtime
        .block_on(async { served.ui.runs().set_parallel(Some(1)).await })
        .map_err(|error| error.to_string())?;
    page.wait_for("label:a first one.txt")?;
    assert_eq!(top(&page)?, before);
    assert!(page.shows("+600: press to fold it."));

    // With no main, the changes cannot be read.
    served.place.git_in("worktree", &["update-ref", "-d", main]);

    served
        .runtime
        .block_on(async {
            let runs = served.ui.runs();

            runs.restart("flow-12".to_owned(), Some("Write".to_owned()), None)
                .await
        })
        .map_err(|error| error.to_string())?;
    says(&mut page, "409 Conflict: the repository")?;
    assert!(page.shows("line 300"));
    assert!(page.shows("a first one.txt"));

    served
        .place
        .git_in("worktree", &["update-ref", main, "HEAD~2"]);
    served
        .runtime
        .block_on(async { served.ui.runs().stop("flow-12".to_owned()).await })
        .map_err(|error| error.to_string())?;
    page.wait_until("no reason any more", WAIT, |screen| {
        !screen
            .texts()
            .iter()
            .any(|text| text.starts_with("409 Conflict"))
    })?;
    assert!(page.shows("line 300"));
    Ok(())
}

/// The tab of the findings shows the points of a report that flow took, under the kind that the workflow declares.
#[test]
fn the_tab_of_the_findings_shows_the_points_of_the_reports() -> Result<(), String> {
    let served = Served::start();
    let agent = Caller::Agent(Some(("flow-12", "1-write")));

    served.queue(12);
    served.runtime.block_on(async {
        served
            .ui
            .runs()
            .set_parallel(Some(1))
            .await
            .map_err(|error| error.to_string())?;

        while served.flow.show().await["run"]["status"] == "queued" {}

        let points = json!([{"kind": "finding", "text": "A press is lost."}]);
        let done = served.place.report("write", "done", points);

        served.flow.call(agent, "task_report", done).await.map(drop)
    })?;

    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("label:flow-12, Read, at work")?;
    page.press("label:Findings")?;
    page.wait_for("text:F1  A press is lost.")?;
    page.wait_for("text:Something to fix.")
}

#[test]
fn the_settings_change_the_runs_at_once_of_flow_and_go_back_to_the_default() -> Result<(), String> {
    let served = Served::start();
    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("role:tab[Settings]")?;
    // The flow of the test takes no place: 0, where its settings say 1.
    page.wait_for("text:Back to 1")?;

    assert_eq!(
        page.screen().input_text("role:spinbutton[Runs at once]")?,
        Some("0")
    );

    page.press("text:Back to 1")?;
    // The stream brings the count that flow took, and the way back goes.
    page.wait_until("the count of the settings", WAIT, |screen| {
        screen.input_text("role:spinbutton[Runs at once]") == Ok(Some("1"))
    })?;
    page.wait_until("no way back", WAIT, |screen| !screen.shows("Back to 1"))?;

    assert_eq!(count(&served)?, 1);

    // A step of the buttons is sent at once.
    page.press("text:+")?;
    page.wait_for("text:Back to 1")?;
    page.wait_until("the count of the page", WAIT, |screen| {
        screen.input_text("role:spinbutton[Runs at once]") == Ok(Some("2"))
    })?;

    assert_eq!(count(&served)?, 2);
    Ok(())
}

#[test]
fn a_count_typed_while_the_runs_change_is_sent_whole_once_it_is_given() -> Result<(), String> {
    let served = Served::start();
    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("role:tab[Settings]")?;
    page.wait_for("role:spinbutton[Runs at once]")?;
    page.clear("role:spinbutton[Runs at once]")?;
    page.type_text("role:spinbutton[Runs at once]", "1")?;
    // A run comes by the stream between two digits: the side bar counts it.
    served.queue(13);
    page.wait_until("the run in the side bar", WAIT, |screen| {
        screen.match_texts("role:radio[All]") == Ok(vec!["All1".to_owned()])
    })?;

    // Nothing is sent while the count is typed.
    assert_eq!(count(&served)?, 0);

    page.type_text("role:spinbutton[Runs at once]", "2")?;
    page.submit("role:spinbutton[Runs at once]")?;
    page.wait_until("the count sent", WAIT, |screen| {
        screen.input_text("role:spinbutton[Runs at once]") == Ok(Some("12"))
            && screen.shows("Back to 1")
    })?;

    assert_eq!(count(&served)?, 12);
    Ok(())
}

#[test]
fn a_step_made_while_the_field_has_the_focus_is_sent_on_return() -> Result<(), String> {
    let served = Served::start();
    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("role:tab[Settings]")?;
    page.wait_for("text:Back to 1")?;
    // Typing nothing gives the field the focus.
    page.type_text("role:spinbutton[Runs at once]", "")?;
    // The buttons never take the focus: the field keeps it, and shows the step before it is sent.
    page.press("text:+")?;
    page.wait_until("the count stepped", WAIT, |screen| {
        screen.input_text("role:spinbutton[Runs at once]") == Ok(Some("1"))
    })?;

    assert_eq!(count(&served)?, 0);

    page.submit("role:spinbutton[Runs at once]")?;
    // flow takes 1, its default: the way back goes.
    page.wait_until("no way back", WAIT, |screen| !screen.shows("Back to 1"))?;

    assert_eq!(count(&served)?, 1);
    Ok(())
}

#[test]
fn a_field_left_with_nothing_to_send_shows_the_count_that_flow_took_meanwhile() -> Result<(), String>
{
    let served = Served::start();
    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("role:tab[Settings]")?;
    page.wait_for("text:Back to 1")?;
    // Typing nothing gives the field the focus.
    page.type_text("role:spinbutton[Runs at once]", "")?;
    // flow takes its default from elsewhere while the field has the focus: the way back goes, and the field keeps 0.
    served
        .runtime
        .block_on(async { served.ui.runs().set_parallel(None).await })
        .map_err(|error| error.to_string())?;
    page.wait_until("no way back", WAIT, |screen| !screen.shows("Back to 1"))?;

    assert_eq!(
        page.screen().input_text("role:spinbutton[Runs at once]")?,
        Some("0")
    );

    // Tab leaves the field with no edit.
    page.press_key("tab")?;
    page.wait_until("the count of flow", WAIT, |screen| {
        screen.input_text("role:spinbutton[Runs at once]") == Ok(Some("1"))
    })
}

#[test]
fn a_count_of_flow_past_the_most_of_the_field_stays_as_the_field_is_left() -> Result<(), String> {
    let served = Served::start();
    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("role:tab[Settings]")?;
    page.wait_for("text:Back to 1")?;
    set(&served, 20)?;
    page.wait_until("the count of flow", WAIT, |screen| {
        screen.input_text("role:spinbutton[Runs at once]") == Ok(Some("20"))
    })?;
    // Typing nothing gives the field the focus, and Tab leaves it with no edit.
    page.type_text("role:spinbutton[Runs at once]", "")?;
    page.press_key("tab")?;

    assert_eq!(
        page.screen().input_text("role:spinbutton[Runs at once]")?,
        Some("20")
    );
    assert_eq!(count(&served)?, 20);
    Ok(())
}

/// Sets the count of runs at once of `served` to `count`, from outside the page.
fn set(served: &Served, count: u32) -> Result<(), String> {
    served
        .runtime
        .block_on(async { served.ui.runs().set_parallel(Some(count)).await })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// The count of runs at once of `served`, as flow says it.
fn count(served: &Served) -> Result<u32, String> {
    served
        .runtime
        .block_on(async { served.ui.runs().parallel().await })
        .map(|parallel| parallel.count)
        .map_err(|error| error.to_string())
}

#[test]
fn the_page_is_drawn_with_the_theme_of_flow() -> Result<(), String> {
    let quiet: Colour = "#2a2b30".parse().map_err(|_| "a colour")?;
    let served = Served::start_with(|place| {
        fs::write(place.path("theme.toml"), "quiet = \"#2A2B30\"\n").expect("it writes");
        place.add_settings("theme = 'theme.toml'\n");
    });

    served.queue(12);

    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    page.wait_for("label:flow-12, In the queue")?;

    // A run in the queue is a ring in `quiet`.
    let mark = page
        .screen()
        .view_style("label:flow-12, In the queue >> id:mark")?;
    let [red, green, blue] = quiet.rgb();

    assert_eq!(
        mark.map(|mark| mark.border_colors[0]),
        Some(u32::from_be_bytes([red, green, blue, u8::MAX]))
    );
    Ok(())
}

/// A page, given the token and live, with `flow-12` open once it is at work.
fn open_flow_12(served: &Served) -> Result<Headless, String> {
    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.wait_for("label:flow-12, Write, at work")?;
    page.press("label:flow-12, Write, at work")?;
    page.wait_for("text:4thlabs/flow #12, workflow small")?;
    Ok(page)
}

/// Waits until the button `name` takes a press, then presses it.
fn press(page: &mut Headless, name: &str) -> Result<(), String> {
    let button = format!("role:button[{name}]");

    page.wait_until(&format!("{name} takes a press"), WAIT, |screen| {
        screen.enabled(&button).unwrap_or(false)
    })?;
    page.press(&button)
}

#[test]
fn a_question_is_answered_from_the_page_and_the_run_goes_on() -> Result<(), String> {
    let served = Served::working();
    let mut page = open_flow_12(&served)?;

    served.ask("It asks.", json!([
        {"kind": "question", "text": "Which one?", "detail": "Both compile.", "options": ["a", "b"]},
    ]));
    page.wait_for("label:flow-12, Asks you a question")?;
    page.wait_for("text:Which one?")?;
    page.wait_for("text:Both compile.")?;

    page.press("role:radio[b]")?;
    press(&mut page, "Send the answer")?;

    // The stream moves the run, not the answer of the call.
    page.wait_for("label:flow-12, Write, at work")?;
    page.wait_for_gone("text:Which one?", WAIT)?;
    assert_eq!(served.last_said(), "b");
    Ok(())
}

#[test]
fn two_pages_on_a_run_show_the_same_whoever_answers() -> Result<(), String> {
    let served = Served::working();
    let mut one = open_flow_12(&served)?;
    let mut other = open_flow_12(&served)?;

    served.ask(
        "It asks.",
        json!([
            {"kind": "question", "text": "Which one?", "options": ["a", "b"]},
            {"kind": "question", "text": "Why?", "options": []},
        ]),
    );

    for page in [&mut one, &mut other] {
        page.wait_for("text:Which one?")?;
        page.wait_for("text:Why?")?;
    }

    other.press("role:radio[a]")?;
    other.type_text("id:words-1", "Both compile.")?;
    press(&mut other, "Send the answer")?;

    for page in [&mut one, &mut other] {
        page.wait_for("label:flow-12, Write, at work")?;
        page.wait_for_gone("text:Which one?", WAIT)?;
    }

    assert!(
        served
            .calls()
            .contains("Which one?\na\n\nWhy?\nBoth compile."),
        "{}",
        served.calls()
    );

    // The other page answers the next one.
    served.ask(
        "It asks.",
        json!([{"kind": "question", "text": "And then?", "options": []}]),
    );

    for page in [&mut one, &mut other] {
        page.wait_for("text:And then?")?;
    }

    one.type_text("id:words-0", "Merge it.")?;
    press(&mut one, "Send the answer")?;

    for page in [&mut one, &mut other] {
        page.wait_for("label:flow-12, Write, at work")?;
        page.wait_for_gone("text:And then?", WAIT)?;
    }

    assert!(served.calls().contains("Merge it."), "{}", served.calls());
    Ok(())
}

#[test]
fn a_paused_run_restarts_then_stops_from_the_page() -> Result<(), String> {
    let served = Served::working();
    let mut page = open_flow_12(&served)?;

    page.answer_dialogs_myself();
    served.cut();
    page.wait_for("text:Paused")?;
    page.wait_for("text:the agent of write was cut: rate_limit: 429 Too Many Requests")?;

    press(&mut page, "Restart its task")?;
    page.wait_for("label:flow-12, Write, at work")?;
    page.wait_for_gone("text:Paused", WAIT)?;

    press(&mut page, "Stop")?;

    let asked = page
        .pending_dialog()
        .and_then(|dialog| dialog.title.clone());

    assert_eq!(asked.as_deref(), Some("Stop flow-12 for good?"));
    page.answer_dialog(DialogAnswer::Press("Stop it for good".to_owned()))?;
    page.wait_for("label:flow-12, Stopped")?;
    page.wait_for("role:button[Clean]")
}

#[test]
fn a_restart_that_fails_twice_the_same_way_can_be_tried_again() -> Result<(), String> {
    let served = Served::working();
    let mut page = open_flow_12(&served)?;
    let refusal = served.place.path("worktree/terminal-create.json");

    served.cut();
    page.wait_for("text:Paused")?;
    fs::write(&refusal, REFUSAL).map_err(|error| error.to_string())?;

    // The first failure changes why the run is paused, the second changes nothing of it.
    for tried in 1..=2 {
        let before = served.created();

        press(&mut page, "Restart its task")?;
        page.wait_until("the start that fails", WAIT, |_| {
            served.created() == before + 1
        })?;
        page.wait_until("the button takes a press again", WAIT, |screen| {
            screen.enabled("role:button[Restart its task]") == Ok(true)
                && screen
                    .texts()
                    .iter()
                    .any(|text| text.contains("no room for a terminal"))
        })
        .map_err(|error| format!("try {tried}: {error}"))?;
    }

    fs::remove_file(&refusal).map_err(|error| error.to_string())?;
    press(&mut page, "Restart its task")?;
    page.wait_for("label:flow-12, Write, at work")?;
    page.wait_for_gone("text:Paused", WAIT)
}

/// What the made-up `orca` says when it refuses a command.
const REFUSAL: &str =
    r#"{"ok": false, "error": {"code": "no_room", "message": "no room for a terminal"}}"#;

#[test]
fn an_answer_that_flow_cannot_deliver_is_in_the_words_for_the_agent() -> Result<(), String> {
    // The agent keeps its conversation: once it has ended, flow starts it again with the answer.
    let served = Served::working_with(|place| {
        let file = place.path("workflows/small/workflow.toml");
        let text = fs::read_to_string(&file).expect("the workflow");

        fs::write(
            &file,
            text.replace("effort = \"high\"", "effort = \"high\", stateless = false"),
        )
        .expect("it writes");
    });
    let mut page = open_flow_12(&served)?;

    served.ask(
        "It asks.",
        json!([
            {"kind": "question", "text": "Which one?", "options": ["a", "b"]},
            {"kind": "question", "text": "Why?", "options": []},
        ]),
    );
    page.wait_for("text:Which one?")?;

    for (command, says) in [
        (
            "terminal-show",
            r#"{"ok": true, "result": {"terminal": {"connected": false, "preview": ""}}}"#,
        ),
        ("terminal-create", REFUSAL),
    ] {
        fs::write(served.place.path(&format!("worktree/{command}.json")), says)
            .map_err(|error| error.to_string())?;
    }

    page.press("role:radio[a]")?;
    page.type_text("id:words-1", "A long answer.")?;
    press(&mut page, "Send the answer")?;
    page.wait_for("text:Paused")?;

    // Whichever comes first, the refusal of the call or the pause.
    page.wait_until("the answer in the words for the agent", WAIT, |screen| {
        screen.input_text("id:words") == Ok(Some("Which one?\na\n\nWhy?\nA long answer."))
    })
}

#[test]
fn the_words_for_an_agent_go_once_flow_takes_them() -> Result<(), String> {
    let served = Served::working();
    let mut page = open_flow_12(&served)?;
    let refusal = served.place.path("worktree/terminal-send.json");

    served.ask("It asks.", open_question());
    page.wait_for("text:Which one?")?;
    fs::write(&refusal, REFUSAL).map_err(|error| error.to_string())?;
    page.type_text("id:words-0", "The first.")?;
    press(&mut page, "Send the answer")?;
    page.wait_for("role:alert")?;
    page.press("text:Dismiss")?;

    // Taken the second time: the pause that comes later has nothing of it.
    fs::remove_file(&refusal).map_err(|error| error.to_string())?;
    press(&mut page, "Send the answer")?;
    page.wait_for("label:flow-12, Write, at work")?;
    served.cut();
    page.wait_for("text:Paused")?;
    assert_eq!(page.screen().input_text("id:words")?, Some(""));

    // Nor has the next pause the words sent from this one.
    page.type_text("id:words", "Go on.")?;
    press(&mut page, "Send to its agent")?;
    page.wait_for("label:flow-12, Write, at work")?;
    served.cut();
    page.wait_for("text:Paused")?;
    assert_eq!(page.screen().input_text("id:words")?, Some(""));

    // Words typed and not sent stay, whatever answer flow takes meanwhile.
    page.type_text("id:words", "A note.")?;
    served.ask(
        "It asks again.",
        json!([{"kind": "question", "text": "And then?", "options": []}]),
    );
    page.wait_for("text:And then?")?;
    page.type_text("id:words-0", "The second.")?;
    press(&mut page, "Send the answer")?;
    page.wait_for("label:flow-12, Write, at work")?;
    served.cut();
    page.wait_for("text:Paused")?;
    assert_eq!(page.screen().input_text("id:words")?, Some("A note."));
    Ok(())
}

#[test]
fn a_stopped_run_is_cleaned_from_the_page_and_leaves_the_list() -> Result<(), String> {
    let served = Served::start();

    served.queue(12);
    served
        .runtime
        .block_on(async { served.ui.runs().stop("flow-12".to_owned()).await })
        .map_err(|error| error.to_string())?;

    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.answer_dialogs_myself();
    page.press("label:flow-12, Stopped")?;
    press(&mut page, "Clean")?;

    let removes = page
        .pending_dialog()
        .and_then(|dialog| dialog.message.clone());

    assert!(
        removes.as_deref().is_some_and(
            |removes| removes.ends_with("The run leaves every list, and its journal is kept.")
        ),
        "{removes:?}"
    );
    page.answer_dialog(DialogAnswer::Press("Clean it".to_owned()))?;
    page.wait_until("the row of flow-12 gone", WAIT, |screen| {
        !screen.texts().contains(&"flow-12")
    })?;
    page.wait_for("text:Open a run to see it here.")
}

/// A question with no options, which the user answers in words.
fn open_question() -> Value {
    json!([{"kind": "question", "text": "Which one?", "options": []}])
}

/// Where the text `text` is among the texts of the page.
fn at(page: &Headless, text: &str) -> Option<usize> {
    page.screen()
        .texts()
        .iter()
        .position(|shown| *shown == text)
}

#[test]
fn the_story_shows_the_newest_first_and_follows_live() -> Result<(), String> {
    let served = Served::working();
    let mut page = open_flow_12(&served)?;

    served.ask("I ask which one.", open_question());
    page.wait_for("text:I ask which one.")?;
    page.wait_for("text:write, asks you")?;

    served.answer("Take the second.");
    page.wait_for("text:Take the second.")?;
    page.wait_for("text:You")?;

    served.ask("I ask again.", open_question());
    page.wait_for("text:I ask again.")?;

    let order = [
        at(&page, "I ask again."),
        at(&page, "Take the second."),
        at(&page, "I ask which one."),
    ];

    assert!(order.iter().all(Option::is_some), "{order:?}");
    assert!(order.is_sorted(), "{order:?}");
    Ok(())
}

#[test]
fn older_entries_read_the_beginning_of_a_long_journal() -> Result<(), String> {
    let served = Served::working();

    // Twenty-two entries: a question and its answer, eleven times.
    for n in 1..=11 {
        served.ask(&format!("Question {n} is asked."), open_question());
        served.answer(&format!("Answer {n} is given."));
    }

    let mut page = open_flow_12(&served)?;

    // The last twenty are read: the first question and its answer are not.
    page.wait_for("text:Answer 11 is given.")?;
    page.wait_for("text:Question 2 is asked.")?;
    assert!(!page.shows("Question 1 is asked."));
    assert!(!page.shows("Answer 1 is given."));

    press(&mut page, "Older entries")?;
    page.wait_for("text:Question 1 is asked.")?;
    page.wait_for("text:Answer 1 is given.")?;
    page.wait_for_gone("role:button[Older entries]", WAIT)?;
    assert!(at(&page, "Answer 1 is given.") < at(&page, "Question 1 is asked."));
    Ok(())
}

#[test]
fn the_story_of_a_cleaned_run_goes_with_it() -> Result<(), String> {
    let served = Served::working();
    let mut page = open_flow_12(&served)?;

    served.ask("The run asks.", open_question());
    page.wait_for("text:The run asks.")?;

    served
        .runtime
        .block_on(async {
            served.ui.runs().stop("flow-12".to_owned()).await?;
            served.ui.runs().clean("flow-12".to_owned()).await
        })
        .map_err(|error| error.to_string())?;
    page.wait_for("text:Open a run to see it here.")?;
    assert!(!page.shows("The run asks."));
    Ok(())
}

#[test]
fn a_run_started_from_the_page_comes_in_the_list() -> Result<(), String> {
    let served = Served::start();
    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    live(&mut page)?;
    page.press("role:button[New run]")?;

    // No run is known yet: the repository is written.
    page.wait_for("role:radio[small]")?;
    page.press("role:radio[small]")?;
    page.type_text("label:Repository", "4thlabs/flow")?;
    page.type_text("label:Issue or short name", "#7")?;
    page.type_text("label:Title", &"long ".repeat(21))?;
    press(&mut page, "Start the run")?;

    // How long a title is, flow says: its refusal is a toast, and what is typed stays.
    says(&mut page, "422 Unprocessable Entity: ")?;
    page.press("role:button[Dismiss]")?;
    page.clear("label:Title")?;
    page.type_text("label:Title", "The map")?;
    press(&mut page, "Start the run")?;

    // The answer of flow opens nothing: the run comes in the list by the stream.
    page.wait_for("role:button[The run is started]")?;
    page.wait_for("text:Leave it empty to take the issue as it is")?;
    page.press("role:tab[Runs]")?;
    page.wait_for("label:flow-7, In the queue")?;
    page.wait_for("text:The map")?;
    page.wait_for("text:Open a run to see it here.")?;

    // Back on the page, it still says what became of the run.
    page.press("role:button[New run]")?;
    page.wait_for("role:button[The run is started]")
}
