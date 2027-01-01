//! The tickets and the runs whose pull request flow waits for, on the same board.

use flow_api::Place as Spot;
use flow_core::TicketEdit;

use super::*;

/// Runs of `place` with nothing in them and `parallel` places, and a stage that makes the worktree of each run.
async fn board(place: &Place, outside: &Outside, parallel: u32) -> (Stage, PublishedRuns) {
    let stage = Stage::default();

    stage.scene.lock().expect("the scene").worktree = Some(place.path("worktree"));

    let runs = runs(place, &stage, outside, nobody(), parallel).await;

    (stage, runs)
}

/// flow stops: returns once nothing holds a run any more, so that they can be opened again.
async fn leave_all(runs: PublishedRuns) {
    let mut ends = Vec::new();

    for name in runs.names() {
        ends.push(runs.run(&name).await.expect("it is there").at_work());
    }

    drop(runs);

    // It fails once the run is dropped.
    for mut end in ends {
        while end.changed().await.is_ok() {}
    }
}

/// Writes the workflow `name`, whose file is `text`, with the prompts of the one of `place`.
fn copy_workflow(place: &Place, name: &str, text: &str) {
    let folder = place.path(name);

    fs::create_dir(&folder).expect("a folder");

    for entry in fs::read_dir(place.path("workflow")).expect("the folder") {
        let entry = entry.expect("a file");

        fs::copy(entry.path(), folder.join(entry.file_name())).expect("it copies");
    }

    fs::write(folder.join("workflow.toml"), text).expect("it writes");
}

/// What a run on `subject` opens, in a worktree that flow makes.
fn on(place: &Place, subject: &str) -> Opening {
    Opening {
        subject: subject.parse().expect("a subject"),
        worktree: None,
        ..place.opening()
    }
}

/// Puts a run on `subject` in the queue. Gives its name.
async fn queue(runs: &PublishedRuns, place: &Place, subject: &str) -> String {
    let queued = runs.queue(on(place, subject)).await;

    queued.expect("it is in the queue").0
}

/// Adds a ticket on `subject` that comes after the runs `after`. Gives its name.
async fn add(runs: &PublishedRuns, place: &Place, subject: &str, after: &[&str]) -> String {
    let after = after.iter().map(|&name| name.to_owned()).collect();
    let added = runs.add_ticket(on(place, subject), after).await;

    added.expect("it is added").name
}

async fn change(runs: &PublishedRuns, name: &str, edit: TicketEdit) {
    let changed = runs.change_ticket(name, edit).await.expect("it is known");

    changed.expect("it is a ticket");
}

/// The user lets the ticket `name` start.
async fn let_start(runs: &PublishedRuns, name: &str) {
    let edit = TicketEdit {
        to_sort: Some(false),
        ..TicketEdit::default()
    };

    change(runs, name, edit).await;
}

/// The names of the tickets, in their order.
fn tickets(runs: &PublishedRuns) -> Vec<String> {
    let tickets = runs.tickets().into_iter();

    tickets.map(|ticket| ticket.name).collect()
}

/// The status of each run of the list.
fn listed(runs: &PublishedRuns) -> Vec<(String, Status)> {
    let views = runs.views().into_iter();

    views.map(|run| (run.name, run.status)).collect()
}

/// The runs `expected`, as [`listed`] gives them.
fn are<const N: usize>(expected: [(&str, Status); N]) -> Vec<(String, Status)> {
    let expected = expected.into_iter();

    expected
        .map(|(name, status)| (name.to_owned(), status))
        .collect()
}

/// The run `name` stops, which frees its place.
async fn stop(runs: &PublishedRuns, name: &str) {
    let mut run = runs.run(name).await.expect("it is there");

    run.stop().await.expect("it stops");
}

/// The run `name`, whose agent writes, has its pull request opened, and waits for its checks.
async fn publishes(runs: &PublishedRuns, place: &Place, outside: &Outside, name: &str) {
    outside.set(|world| {
        world.calls.clear();
        world.is_ahead = true;
        world.status = Ok(PullStatus::Waiting);
    });
    act(runs, place, name, "write").await;
    is_opened(runs, outside, name).await;
}

/// Waits until the pull request of the run `name` was opened, with no question on one from before.
async fn is_opened(runs: &PublishedRuns, outside: &Outside, name: &str) {
    assert_eq!(outside.hears("bring").await, ["bring"]);
    becomes(runs, name, &Status::Waiting).await;

    let calls = outside.calls();

    assert!(
        matches!(calls.as_slice(), [call] if call.starts_with("publish issue-12: ")),
        "{calls:?}"
    );
}

/// The forge says `found` at the next look, and the run `name` is then `status`.
async fn finds(
    runs: &PublishedRuns,
    outside: &Outside,
    name: &str,
    found: PullStatus,
    status: &Status,
) {
    outside.is(found);
    pass(MINUTE * 5).await;
    becomes(runs, name, status).await;
}

fn red() -> PullStatus {
    PullStatus::Red("the build failed".to_owned())
}

/// What `run.json` of the run `name` holds.
fn kept(place: &Place, name: &str) -> serde_json::Value {
    let file = place.path("runs").join(name).join("run.json");

    serde_json::from_str(&fs::read_to_string(file).expect("it is there")).expect("JSON")
}

#[tokio::test]
async fn a_run_back_in_the_queue_after_its_pull_request_is_no_ticket() {
    for found in [red(), PullStatus::Merged] {
        let (place, outside) = (place(), Outside::new());

        // An agent has something to do after the merge too.
        fs::write(
            place.path("workflow/workflow.toml"),
            PUBLISHES.replace(r#"id = "P2", to = "End""#, r#"id = "P2", to = "Mend""#),
        )
        .expect("it writes");

        let (_, runs) = board(&place, &outside, 9).await;
        let name = queue(&runs, &place, "#1").await;

        runs.launch().await;
        publishes(&runs, &place, &outside, &name).await;

        // Another run of the same subject starts meanwhile: it is no earlier one.
        assert_eq!(queue(&runs, &place, "#1").await, "flow-1-2");
        runs.launch().await;
        assert_eq!(
            kept(&place, "flow-1-2")["earlier"],
            serde_json::json!(["flow-1"])
        );

        finds(&runs, &outside, &name, found, &Status::Queued).await;
        assert_eq!(
            listed(&runs),
            are([("flow-1", Status::Queued), ("flow-1-2", Status::Working)])
        );
        assert_eq!(tickets(&runs), Vec::<String>::new());

        let changed = runs.change_ticket(&name, TicketEdit::default()).await;
        let error = changed.expect("it is known").expect_err("it was started");

        assert!(error.to_string().contains("never started"), "{error}");

        runs.launch().await;
        becomes(&runs, &name, &Status::Working).await;
        assert_eq!(runs.run(&name).await.expect("it is there").state(), "Mend");
        assert_eq!(kept(&place, &name)["earlier"], serde_json::json!([]));
    }
}

#[tokio::test]
async fn a_run_back_in_the_queue_goes_before_the_tickets_made_after_it() {
    let (place, outside) = (place(), Outside::new());
    let (_, runs) = board(&place, &outside, 1).await;

    for subject in ["#1", "#2", "#3"] {
        queue(&runs, &place, subject).await;
    }

    runs.launch().await;
    publishes(&runs, &place, &outside, "flow-1").await;

    // A run that waits, then one that is ready, leaves its place to a ticket.
    runs.launch().await;
    assert_eq!(tickets(&runs), ["flow-3"]);
    publishes(&runs, &place, &outside, "flow-2").await;
    finds(&runs, &outside, "flow-2", PullStatus::Ready, &ready()).await;
    becomes(&runs, "flow-1", &ready()).await;
    runs.launch().await;
    assert_eq!(
        listed(&runs),
        are([
            ("flow-1", ready()),
            ("flow-2", ready()),
            ("flow-3", Status::Working)
        ])
    );

    queue(&runs, &place, "#4").await;
    finds(&runs, &outside, "flow-1", red(), &Status::Queued).await;
    becomes(&runs, "flow-2", &Status::Queued).await;

    // One place, which is taken.
    runs.launch().await;
    becomes(&runs, "flow-1", &Status::Queued).await;

    for name in ["flow-3", "flow-1", "flow-2"] {
        assert_eq!(tickets(&runs), ["flow-4"]);
        becomes(&runs, name, &Status::Working).await;
        stop(&runs, name).await;
        runs.launch().await;
    }

    becomes(&runs, "flow-4", &Status::Working).await;
}

#[tokio::test]
async fn a_run_back_in_the_queue_has_its_place_in_the_order_of_the_user() {
    let (place, outside) = (place(), Outside::new());
    let (_, runs) = board(&place, &outside, 1).await;

    for subject in ["#1", "#2"] {
        queue(&runs, &place, subject).await;
    }

    // The user has it go first, and lets it start only later.
    let urgent = add(&runs, &place, "#3", &[]).await;
    let first = TicketEdit {
        place: Some(Spot::Before("flow-1".to_owned())),
        ..TicketEdit::default()
    };

    change(&runs, &urgent, first).await;
    runs.launch().await;
    publishes(&runs, &place, &outside, "flow-1").await;
    runs.launch().await;
    becomes(&runs, "flow-2", &Status::Working).await;
    let_start(&runs, &urgent).await;
    queue(&runs, &place, "#4").await;
    finds(&runs, &outside, "flow-1", red(), &Status::Queued).await;

    for name in ["flow-2", "flow-3", "flow-1", "flow-4"] {
        runs.launch().await;
        becomes(&runs, name, &Status::Working).await;
        stop(&runs, name).await;
    }
}

/// flow sees the merge, which ends the run. The user says it all the same for what comes after the run.
#[tokio::test]
async fn a_merge_that_flow_sees_frees_no_ticket() {
    let (place, outside) = (place(), Outside::new());
    let (_, runs) = board(&place, &outside, 9).await;
    let name = queue(&runs, &place, "#1").await;
    let next = add(&runs, &place, "#2", &[&name]).await;
    let refused = async |status: &Status| {
        let said = runs.merged(&name).await.expect("it is known");
        let error = said.expect_err("it is not over").to_string();

        assert!(
            error.starts_with(&format!("the run is {status}: ")),
            "{error}"
        );
    };

    let_start(&runs, &next).await;
    runs.launch().await;
    publishes(&runs, &place, &outside, &name).await;
    refused(&Status::Waiting).await;
    finds(&runs, &outside, &name, PullStatus::Ready, &ready()).await;
    refused(&ready()).await;

    finds(&runs, &outside, &name, PullStatus::Merged, &Status::Ended).await;
    runs.launch().await;
    assert_eq!(listed(&runs), are([("flow-1", Status::Ended)]));
    assert_eq!(runs.tickets()[0].waits_for, ["flow-1"]);

    let freed = runs.merged(&name).await.expect("it is known");

    assert_eq!(freed.expect("it is over"), ["flow-2"]);

    // Sent back to its pull request before the ticket started, its work is merged no more.
    outside.set(|world| {
        world.calls.clear();
        world.status = Ok(PullStatus::Waiting);
    });

    let sent = runs.restart(&name, Some("Publish"), None).await;

    drop(sent.expect("it is there").expect("it goes on"));
    assert_eq!(runs.tickets()[0].waits_for, ["flow-1"]);
    runs.launch().await;
    is_opened(&runs, &outside, &name).await;
    assert_eq!(listed(&runs), are([("flow-1", Status::Waiting)]));

    finds(&runs, &outside, &name, PullStatus::Merged, &Status::Ended).await;
    assert_eq!(runs.tickets()[0].waits_for, ["flow-1"]);

    let freed = runs.merged(&name).await.expect("it is known");

    assert_eq!(freed.expect("it is over"), ["flow-2"]);
    runs.launch().await;
    assert_eq!(tickets(&runs), Vec::<String>::new());
    becomes(&runs, "flow-2", &Status::Working).await;
}

#[tokio::test]
async fn a_ticket_may_begin_with_a_task_with_no_agent() {
    let (place, outside) = (place(), Outside::new());
    let (stage, runs) = board(&place, &outside, 1).await;

    copy_workflow(
        &place,
        "publishes",
        &PUBLISHES.replace(r#"first = "Write""#, r#"first = "Publish""#),
    );
    fs::write(place.path("publishes/publish.md"), "A title").expect("it writes");

    queue(&runs, &place, "#1").await;
    runs.launch().await;

    let opening = Opening {
        workflow: "publishes".to_owned(),
        ..on(&place, "#2")
    };
    let added = runs.add_ticket(opening, vec![]).await.expect("it is added");

    let_start(&runs, &added.name).await;
    queue(&runs, &place, "#3").await;

    // It waits for a place as any ticket, though it takes none.
    runs.launch().await;
    assert_eq!(tickets(&runs), ["flow-2", "flow-3"]);
    assert_eq!(outside.calls(), Vec::<String>::new());

    stop(&runs, "flow-1").await;
    runs.launch().await;
    is_opened(&runs, &outside, "flow-2").await;

    let now = are([
        ("flow-1", Status::Stopped),
        ("flow-2", Status::Waiting),
        ("flow-3", Status::Working),
    ]);

    assert_eq!(tickets(&runs), Vec::<String>::new());
    assert_eq!(listed(&runs), now);

    leave_all(runs).await;

    let runs = super::runs(&place, &stage, &outside, nobody(), 1).await;

    assert_eq!(tickets(&runs), Vec::<String>::new());
    assert_eq!(listed(&runs), now);
}

#[tokio::test]
async fn flow_starts_again_with_each_kind_of_run() {
    for (found, status) in [
        (PullStatus::Waiting, Status::Waiting),
        (PullStatus::Ready, ready()),
    ] {
        let (place, outside) = (place(), Outside::new());
        let (stage, runs) = board(&place, &outside, 9).await;

        for subject in ["#1", "#2"] {
            queue(&runs, &place, subject).await;
        }

        runs.launch().await;
        publishes(&runs, &place, &outside, "flow-1").await;
        finds(&runs, &outside, "flow-1", red(), &Status::Queued).await;
        publishes(&runs, &place, &outside, "flow-2").await;
        finds(&runs, &outside, "flow-2", found, &status).await;

        copy_workflow(&place, "other", PUBLISHES);

        let opening = Opening {
            workflow: "other".to_owned(),
            ..on(&place, "#3")
        };
        let added = runs.add_ticket(opening, vec![]).await.expect("it is added");

        let_start(&runs, &added.name).await;
        leave_all(runs).await;
        fs::write(place.path("other/workflow.toml"), "first = 1").expect("it writes");
        outside.calls();

        let runs = super::runs(&place, &stage, &outside, nobody(), 1).await;

        // With no wait for the next minute.
        outside.hears("status").await;
        outside.hears("bring").await;
        becomes(&runs, "flow-2", &status).await;

        // The queue goes on, and the ticket takes the place of none.
        runs.launch().await;
        becomes(&runs, "flow-1", &Status::Working).await;
        assert_eq!(listed(&runs).len(), 2);
        assert_eq!(tickets(&runs), ["flow-3"]);
        assert!(runs.tickets()[0].problem.is_some());
    }
}

/// flow stopped after the journal had that the user sent a run to a state, and before `run.json` did.
#[tokio::test]
async fn a_run_sent_to_a_state_just_before_a_stop_is_there() {
    for (state, status) in [("Publish", Status::Waiting), ("Mend", Status::Working)] {
        let (place, outside) = (place(), Outside::new());
        let (stage, runs) = board(&place, &outside, 9).await;
        let names = ["flow-1", "flow-2"];

        queue(&runs, &place, "#1").await;
        runs.launch().await;
        publishes(&runs, &place, &outside, "flow-1").await;
        add(&runs, &place, "#2", &[]).await;

        let file = |name: &str| place.path("runs").join(name).join("run.json");
        let before = names.map(|name| fs::read(file(name)).expect("it is there"));

        for name in names {
            let sent = runs.restart(name, Some(state), Some("The typo.")).await;

            drop(sent.expect("it is there").expect("it is sent"));
        }

        leave_all(runs).await;

        for (name, before) in names.into_iter().zip(before) {
            fs::write(file(name), before).expect("it writes");
        }

        outside.calls();

        let runs = super::runs(&place, &stage, &outside, nobody(), 9).await;
        let why = format!("flow stopped while it sent the run to {state}: restart its task");

        assert_eq!(listed(&runs), are([("flow-1", paused(&why))]));
        assert_eq!(tickets(&runs), ["flow-2"]);

        let restarted = runs.restart("flow-1", None, None).await;

        drop(restarted.expect("it is there").expect("it goes on"));

        // The link of before is forgotten: the forge is asked for the one that is open.
        if status == Status::Waiting {
            is_opened(&runs, &outside, "flow-1").await;
        }

        let_start(&runs, "flow-2").await;
        runs.launch().await;
        becomes(&runs, "flow-2", &status).await;
        assert_eq!(
            listed(&runs),
            are([("flow-1", status.clone()), ("flow-2", status)])
        );

        for name in names {
            assert_eq!(runs.run(name).await.expect("it is there").state(), state);
        }
    }
}

/// A look waits for who has the run, as the one of each minute does, and has it once it is cleaned.
#[tokio::test]
async fn a_look_that_waits_for_a_clean_does_nothing() {
    for is_merged in [true, false] {
        let (place, outside) = (place(), Outside::new());
        let (_, runs) = board(&place, &outside, 9).await;
        let name = queue(&runs, &place, "#1").await;

        runs.launch().await;
        publishes(&runs, &place, &outside, &name).await;

        if is_merged {
            finds(&runs, &outside, &name, PullStatus::Merged, &Status::Ended).await;
        }

        let mut held = runs.run(&name).await.expect("it is there");

        if !is_merged {
            held.stop().await.expect("it stops");
        }

        outside.calls();

        let clean = async {
            let cleaned = runs.clean(&name).await.expect("it is there");

            cleaned.expect("it is cleaned")
        };
        let look = async {
            let mut run = runs.run(&name).await.expect("it is there");

            look(&mut run).await;
            run.advance().await.expect("there is nothing to act on");
        };
        let release = async { drop(held) };
        let (folder, (), ()) = tokio::join!(biased; clean, look, release);
        let text = fs::read_to_string(folder.join("run.json")).expect("it is there");
        let kept: serde_json::Value = serde_json::from_str(&text).expect("JSON");

        assert_eq!(outside.calls(), Vec::<String>::new());
        assert_eq!(kept["worktree"], serde_json::Value::Null);
        assert!(!place.path("runs").join(&name).exists());
        assert_eq!(listed(&runs), are([]));
    }
}
