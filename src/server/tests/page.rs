//! The UI as a page of the program: nsh's headless engine opens it at the address of a flow that runs with a made-up
//! `orca`, and the test types the token in it, as the user would.

use std::fs;
use std::time::Duration;

use flow_api::{ApiClient, Colour, NewRun, Runs as _};
use nsh_engine::geometry::{px, size};
use nsh_engine::{EngineConfig, Idiom, Root};
use nsh_testing::Headless;
use tokio::runtime::Runtime;

use place::{Flow, Place};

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
    let working: Colour = "#2a2b30".parse().map_err(|_| "a colour")?;
    let served = Served::start_with(|place| {
        fs::write(place.path("theme.toml"), "working = \"#2A2B30\"\n").expect("it writes");
        place.add_settings("theme = 'theme.toml'\n");
    });

    served.queue(12);

    let mut page = served.open();

    give(&mut page, &served.flow.token)?;
    page.wait_for("label:flow-12, In the queue")?;

    // A run in the queue is a ring in `working`.
    let mark = page
        .screen()
        .view_style("label:flow-12, In the queue >> id:mark")?;
    let [red, green, blue] = working.rgb();

    assert_eq!(
        mark.map(|mark| mark.border_colors[0]),
        Some(u32::from_be_bytes([red, green, blue, u8::MAX]))
    );
    Ok(())
}
