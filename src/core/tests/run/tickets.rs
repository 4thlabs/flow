//! The tickets: the runs that flow keeps and that are not started yet.

use std::env;
use std::ops::RangeInclusive;

use flow_api::{NewRun, Place as Spot, Ticket};
use flow_core::TicketEdit;
use flow_test::Draw;

use super::*;

/// Runs of `place` with nothing in them, and a stage that makes the worktree of each run.
async fn board(place: &Place) -> (Stage, Runs<Stage, Stage>) {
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
    runs: &Runs<Stage, Stage>,
    place: &Place,
    subject: &str,
    after: &[&str],
) -> Result<String, RunError> {
    let after = after.iter().map(|&name| name.to_owned()).collect();

    let added = runs.add_ticket(ticket_on(place, subject), after).await?;

    assert!(added.to_sort);
    Ok(added.name)
}

/// The names of the runs of the list.
fn listed(runs: &Runs<Stage, Stage>) -> Vec<String> {
    runs.views().into_iter().map(|run| run.name).collect()
}

/// The names of the tickets, in their order.
fn tickets(runs: &Runs<Stage, Stage>) -> Vec<String> {
    runs.tickets()
        .into_iter()
        .map(|ticket| ticket.name)
        .collect()
}

/// The user says that the work of the run `name` is merged, which is taken.
async fn merged(runs: &Runs<Stage, Stage>, name: &str) -> Vec<String> {
    let merged = runs.merged(name).await.expect("it is known");

    merged.expect("it is over")
}

/// What `tickets.json` of `place` holds.
fn kept_tickets(place: &Place) -> serde_json::Value {
    let text = fs::read_to_string(place.path("runs/tickets.json")).expect("it is there");

    serde_json::from_str(&text).expect("JSON")
}

/// Changes the ticket `name`, which is there.
async fn change(
    runs: &Runs<Stage, Stage>,
    name: &str,
    edit: TicketEdit,
) -> Result<Ticket, RunError> {
    runs.change_ticket(name, edit).await.expect("it is known")
}

/// The user lets the ticket `name` start.
async fn let_start(runs: &Runs<Stage, Stage>, name: &str) {
    let edit = TicketEdit {
        to_sort: Some(false),
        ..TicketEdit::default()
    };
    let ticket = change(runs, name, edit).await.expect("it is a ticket");

    assert!(!ticket.to_sort);
}

/// The user moves the ticket `name` to `place`.
async fn put(runs: &Runs<Stage, Stage>, name: &str, place: Spot) {
    let edit = TicketEdit {
        place: Some(place),
        ..TicketEdit::default()
    };

    change(runs, name, edit).await.expect("it is a ticket");
}

/// The run `name`, whose task is at `state`, goes to its end.
async fn end(runs: &Runs<Stage, Stage>, place: &Place, name: &str) {
    let mut run = runs.run(name).await.expect("it is there");

    if run.state() == "Write" {
        give(&mut run, place, "write", Outcome::Done, vec![]).await;
    }

    give(&mut run, place, "read", Outcome::Done, vec![]).await;
    assert_eq!(*run.status(), Status::Ended);
}

/// flow stops, and starts again.
async fn reopen(place: &Place, stage: &Stage, runs: Runs<Stage, Stage>) -> Runs<Stage, Stage> {
    let mut ends = Vec::new();

    for name in runs.names() {
        ends.push(runs.run(&name).await.expect("it is there").at_work());
    }

    drop(runs);

    // As `leave` does, for every run.
    for mut end in ends {
        while end.changed().await.is_ok() {}
    }

    open(place, stage).await
}

/// The agents started since the last look: the title of each one, and the first line of its prompt, as a run sent to a
/// state has more after it.
fn starts(stage: &Stage) -> Vec<String> {
    let calls = stage.calls();
    let starts = calls.iter().filter_map(|call| {
        let (_, start) = call.strip_prefix("start ")?.split_once(' ')?;

        start.lines().next().map(str::to_owned)
    });

    starts.collect()
}

#[tokio::test]
async fn a_ticket_to_sort_never_starts() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let opening = Opening {
        title: Some("The board".parse().expect("a title")),
        ..ticket_on(&place, "#1")
    };
    let added = runs.add_ticket(opening, vec![]).await.expect("it is added");
    let name = added.name.clone();

    assert_eq!(name, "flow-1");
    runs.launch().await;

    let shown = runs.tickets();

    assert_eq!(shown, [added]);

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

    // The user lets two of them start.
    let_start(&runs, "flow-2").await;
    let_start(&runs, "flow-3").await;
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
    // Each ticket that comes after it is told, one that is not free yet too.
    assert_eq!(
        told(&mut changes),
        ["flow-1", "flow-2", "flow-3", "flow-4"].map(|name| Change::Run {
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

    let kept = kept_tickets(&place);

    assert_eq!(kept["to_sort"], serde_json::json!(["flow-1-2"]));
    assert_eq!(kept["after"], serde_json::json!({}));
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
    let opened = Runs::open(stage.runner(), stage, place.0.path(), &folder, nobody(), 9).await;
    let error = opened.expect_err("it is wrong").to_string();

    assert!(error.contains("tickets.json"), "{error}");
}

#[tokio::test]
async fn the_first_ticket_in_the_order_starts_first() {
    let place = Place::new();
    let (stage, mut runs) = board(&place).await;

    runs.set_parallel(Some(1)).await.expect("it is kept");

    for subject in ["#1", "#2", "#3", "#4"] {
        let name = add(&runs, &place, subject, &[]).await.expect("it is added");

        // The third one is the only one left to sort.
        if name != "flow-3" {
            let_start(&runs, &name).await;
        }
    }

    // With no order given, the oldest.
    runs.launch().await;
    assert_eq!(listed(&runs), ["flow-1", "flow-2", "flow-4"]);
    assert_eq!(tickets(&runs), ["flow-2", "flow-3", "flow-4"]);

    put(&runs, "flow-4", Spot::Before("flow-2".to_owned())).await;
    put(&runs, "flow-3", Spot::Before("flow-4".to_owned())).await;
    assert_eq!(tickets(&runs), ["flow-3", "flow-4", "flow-2"]);

    // One made later comes after them, and the order is there once flow is there again.
    let late = add(&runs, &place, "#5", &[]).await.expect("it is added");

    runs = reopen(&place, &stage, runs).await;
    assert_eq!(tickets(&runs), ["flow-3", "flow-4", "flow-2", "flow-5"]);
    put(&runs, "flow-3", Spot::Last).await;
    assert_eq!(tickets(&runs), ["flow-4", "flow-2", "flow-5", "flow-3"]);

    // The run that started before the moves kept its place, before them, and takes it again after its end.
    end(&runs, &place, "flow-1").await;

    let restarted = runs.restart("flow-1", Some("Read"), None).await;

    drop(restarted.expect("it is there").expect("it goes on"));
    let_start(&runs, &late).await;
    stage.calls();

    for (name, title) in [
        ("flow-1", "#1 read"),
        ("flow-4", "#4 write"),
        ("flow-2", "#2 write"),
        ("flow-5", "#5 write"),
    ] {
        runs.launch().await;

        let started = starts(&stage);

        assert_eq!(started.len(), 1, "{started:?}");
        assert!(started[0].contains(title), "{title}: {started:?}");
        end(&runs, &place, name).await;
        stage.calls();
    }

    runs.launch().await;
    assert_eq!(starts(&stage), Vec::<String>::new());
    assert_eq!(tickets(&runs), ["flow-3"]);
}

/// A second workflow beside the one of `place`, called `other`, which begins at `first`.
fn other_workflow(place: &Place, first: &str) {
    let folder = place.path("other");

    fs::create_dir(&folder).expect("a folder");

    for file in ["rules.md", "write.md", "mend.md", "read.md"] {
        fs::copy(place.path("workflow").join(file), folder.join(file)).expect("it is copied");
    }

    let text = WORKFLOW.replace("first = \"Write\"", &format!("first = {first:?}"));

    fs::write(folder.join("workflow.toml"), text).expect("it writes");
}

#[tokio::test]
async fn a_ticket_works_on_what_it_was_changed_to() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let name = add(&runs, &place, "#1", &[]).await.expect("it is added");
    let state = async || {
        let run = runs.run(&name).await.expect("it is there");

        run.state().to_owned()
    };
    let opening = Opening {
        title: Some("Another one".parse().expect("a title")),
        brief: "Another brief".parse().expect("a brief"),
        ..ticket_on(&place, "#2")
    };
    let mut changes = runs.changes();
    let edit = TicketEdit {
        opening: Some(opening.clone()),
        ..TicketEdit::default()
    };
    let ticket = change(&runs, &name, edit).await.expect("it is changed");

    // Its name stays, as the one of its folder.
    assert_eq!(ticket.name, "flow-1");
    assert_eq!(ticket.run, NewRun::from(&opening));
    assert_eq!(runs.tickets(), std::slice::from_ref(&ticket));
    assert!(is_only(&told(&mut changes), &name));

    // It begins at the first state of its workflow as the files are now, with another workflow or with the same one.
    other_workflow(&place, "Read");

    let edit = TicketEdit {
        opening: Some(Opening {
            workflow: "other".to_owned(),
            ..opening.clone()
        }),
        ..TicketEdit::default()
    };

    change(&runs, &name, edit).await.expect("it is changed");
    assert_eq!(state().await, "Read");

    let file = place.path("other/workflow.toml");
    let text = fs::read_to_string(&file).expect("it is there");

    fs::write(&file, text.replace("first = \"Read\"", "first = \"Mend\"")).expect("it writes");

    // A move reads nothing.
    put(&runs, &name, Spot::Last).await;
    assert_eq!(state().await, "Read");
    let_start(&runs, &name).await;
    assert_eq!(state().await, "Mend");
    runs.launch().await;
    assert_eq!(
        starts(&stage),
        ["[4thlabs/flow #2 mend] (Be brief.) Mend 0 anew."]
    );
}

/// The user sent the ticket to a state, with words for its agent: no change takes it elsewhere.
#[tokio::test]
async fn a_ticket_sent_to_a_state_stays_there() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let name = add(&runs, &place, "#1", &[]).await.expect("it is added");
    let restarted = runs.restart(&name, Some("Mend"), Some("The typo.")).await;

    drop(restarted.expect("it is there").expect("it stays"));
    other_workflow(&place, "Read");

    let before = runs.tickets();
    let other = TicketEdit {
        opening: Some(Opening {
            workflow: "other".to_owned(),
            ..ticket_on(&place, "#1")
        }),
        ..TicketEdit::default()
    };
    let error = change(&runs, &name, other).await.expect_err("its words");

    assert!(
        error.to_string().contains("takes no other workflow"),
        "{error}"
    );

    // Nor does it start at a state that is gone.
    let file = place.path("workflow/workflow.toml");
    let text = fs::read_to_string(&file).expect("it is there");

    fs::write(&file, text.replace("Mend", "Repair")).expect("it writes");

    let start = TicketEdit {
        to_sort: Some(false),
        ..TicketEdit::default()
    };
    let error = change(&runs, &name, start).await.expect_err("it is gone");

    assert!(
        error.to_string().contains(
            "the state \"Mend\" of the workflow \"workflow\", which the workflow no longer has"
        ),
        "{error}"
    );
    assert_eq!(runs.tickets(), before);

    // It stays at its state with the same workflow, and its agent gets the words.
    fs::write(&file, text).expect("it writes");

    let edit = TicketEdit {
        opening: Some(ticket_on(&place, "#2")),
        to_sort: Some(false),
        ..TicketEdit::default()
    };

    change(&runs, &name, edit).await.expect("it is changed");
    stage.calls();
    runs.launch().await;

    let calls = stage.calls();

    assert!(calls[1].contains("#2 mend]"), "{calls:?}");
    assert!(calls[1].contains("The typo."), "{calls:?}");
}

/// A change writes two files. When one of them cannot be written, the ticket is as it was, or to sort: it never starts
/// with a part of the change.
#[tokio::test]
async fn a_change_that_is_written_in_part_starts_nothing_wrong() {
    for (was_free, to_sort, waits) in [
        (true, Some(true), false),
        (true, Some(false), true),
        (true, None, false),
        (false, Some(false), false),
        (false, Some(false), true),
    ] {
        for fails in ["tickets.json.new", "flow-1/run.json.new"] {
            println!("free {was_free}, to sort {to_sort:?}, waits {waits}, {fails} fails");

            let place = Place::new();
            let (stage, runs) = board(&place).await;
            let name = add(&runs, &place, "#1", &[]).await.expect("it is added");
            let other = add(&runs, &place, "#9", &[]).await.expect("it is added");

            if was_free {
                let_start(&runs, &name).await;
            }

            // flow writes a file under this name first, and a folder there keeps it from it.
            let in_the_way = place.path("runs").join(fails);
            let opening = Opening {
                brief: "changed".parse().expect("a brief"),
                ..ticket_on(&place, "#1")
            };
            let edit = TicketEdit {
                opening: Some(opening),
                to_sort,
                after: waits.then(|| vec![other.clone()]),
                ..TicketEdit::default()
            };

            fs::create_dir(&in_the_way).expect("a folder");

            let before = runs.tickets();
            let mut changes = runs.changes();
            let changed = change(&runs, &name, edit.clone()).await;

            assert!(changed.is_err());
            assert!(is_only(&told(&mut changes), &name));
            fs::remove_dir(&in_the_way).expect("it is there");

            // What is kept is what flow finds once it is there again.
            let kept = runs.tickets();
            let runs = reopen(&place, &stage, runs).await;

            assert_eq!(runs.tickets(), kept);

            // What the change has it wait for is merged: it was done elsewhere, and its ticket taken away.
            let cleaned = runs.clean(&other).await.expect("it is there");

            cleaned.expect("it is cleaned");
            merged(&runs, &other).await;
            runs.launch().await;

            let started = starts(&stage);

            if was_free && fails.starts_with("tickets") {
                // Nothing of it is kept: the user let the ticket start as it was.
                assert_eq!(kept, before);
                assert_eq!(
                    started,
                    ["[4thlabs/flow #1 write] (Be brief.) Write #12 on issue-12."]
                );
            } else {
                assert_eq!(started, Vec::<String>::new());
                assert!(kept[0].to_sort);

                // Said again, it is done whole.
                let ticket = change(&runs, &name, edit).await.expect("it is changed");

                assert_eq!(
                    (ticket.to_sort, &*ticket.run.brief, ticket.after.len()),
                    (to_sort.unwrap_or(true), "changed", usize::from(waits))
                );
            }
        }
    }
}

/// A ticket that the user sent to no state begins at the first state of its workflow as it is when flow starts, were the
/// one before still there or not.
#[tokio::test]
async fn a_ticket_takes_the_first_state_that_its_workflow_has_when_flow_starts() {
    let renamed = WORKFLOW.replace("\"Write\"", "\"Draft\"");
    let renamed = renamed.replace("[state.Write]", "[state.Draft]");

    for (workflow, start) in [
        (
            WORKFLOW.replace("first = \"Write\"", "first = \"Read\""),
            "[4thlabs/flow #1 read] Read.",
        ),
        (
            renamed,
            "[4thlabs/flow #1 write] (Be brief.) Write #12 on issue-12.",
        ),
    ] {
        let place = Place::new();
        let (stage, runs) = board(&place).await;
        let name = add(&runs, &place, "#1", &[]).await.expect("it is added");

        let_start(&runs, &name).await;
        fs::write(place.path("workflow/workflow.toml"), workflow).expect("it writes");

        let runs = reopen(&place, &stage, runs).await;

        runs.launch().await;
        assert_eq!(starts(&stage), [start]);
    }
}

/// A ticket whose workflow cannot be read, or lost the state where the user sent it, has no agent at work: flow starts
/// with it, and says why it does not start.
#[tokio::test]
async fn a_ticket_whose_workflow_is_wrong_does_not_keep_flow_from_starting() {
    for (case, why) in [
        ("broken", "workflow.toml:1: invalid type"),
        ("gone", "\"other\" names no workflow"),
        (
            "renamed",
            "the workflow no longer has the state \"Mend\", where the run is",
        ),
    ] {
        println!("{case}");

        let place = Place::new();
        let (stage, runs) = board(&place).await;
        let first = start(&runs, ticket_on(&place, "#1"))
            .await
            .expect("it starts");

        other_workflow(&place, "Write");

        let opening = Opening {
            workflow: "other".to_owned(),
            ..ticket_on(&place, "#2")
        };
        let added = runs.add_ticket(opening, vec![first.clone()]).await;
        let name = added.expect("it is added").name;

        if case == "renamed" {
            let restarted = runs.restart(&name, Some("Mend"), Some("The typo.")).await;

            drop(restarted.expect("it is there").expect("it stays"));
        }

        let_start(&runs, &name).await;

        let file = place.path("other/workflow.toml");
        let text = fs::read_to_string(&file).expect("it is there");

        match case {
            "broken" => fs::write(&file, "first = 1").expect("it writes"),
            "gone" => fs::remove_dir_all(place.path("other")).expect("it is there"),
            _ => fs::write(&file, text.replace("Mend", "Repair")).expect("it writes"),
        }

        let runs = reopen(&place, &stage, runs).await;
        let ticket = runs.tickets().remove(0);
        let problem = ticket.problem.expect("it says why");

        assert!(problem.contains(why), "{problem}");
        // The user let it start, and that stays.
        assert!(!ticket.to_sort);
        assert_eq!(ticket.after, [first.as_str()]);

        // The other run goes on, and its merge does not start the ticket.
        end(&runs, &place, &first).await;
        assert_eq!(merged(&runs, &first).await, Vec::<String>::new());
        starts(&stage);
        runs.launch().await;
        assert_eq!(starts(&stage), Vec::<String>::new());
        assert_eq!(listed(&runs), [first.as_str()]);
        assert_eq!(runs.detail(&name), None);

        let mut run = runs.run(&name).await.expect("it is there");
        let error = run.launch().await.expect_err("it has no workflow");

        assert_eq!(error.to_string(), problem);
        drop(run);

        // What reads no workflow is taken, and lets nothing start.
        put(&runs, &name, Spot::Last).await;
        assert_eq!(runs.tickets()[0].problem.as_ref(), Some(&problem));

        let start = TicketEdit {
            to_sort: Some(false),
            ..TicketEdit::default()
        };

        change(&runs, &name, start).await.expect_err("it is wrong");

        match case {
            // It is taken away.
            "broken" => {
                let cleaned = runs.clean(&name).await.expect("it is there");

                cleaned.expect("it is cleaned");
                assert!(runs.tickets().is_empty());
            }
            // Mended, it starts once the user lets it again.
            "gone" => {
                other_workflow(&place, "Read");
                let_start(&runs, &name).await;
                assert_eq!(runs.tickets()[0].problem, None);
                runs.launch().await;
                assert_eq!(starts(&stage), ["[4thlabs/flow #2 read] Read."]);
            }
            // Or once flow starts again, as the user had let it.
            _ => {
                fs::write(&file, text).expect("it writes");

                let runs = reopen(&place, &stage, runs).await;

                assert_eq!(runs.tickets()[0].problem, None);
                runs.launch().await;
                assert!(starts(&stage)[0].contains("#2 mend]"));
            }
        }
    }
}

/// A run that has started may have an agent at work, and one that went back to the queue has its work: flow does not
/// start without their workflow.
#[tokio::test]
async fn a_started_run_whose_workflow_is_wrong_keeps_flow_from_starting() {
    for is_back in [false, true] {
        let place = Place::new();
        let (stage, runs) = board(&place).await;
        let name = start(&runs, ticket_on(&place, "#1"))
            .await
            .expect("it starts");

        if is_back {
            end(&runs, &place, &name).await;

            let restarted = runs.restart(&name, Some("Read"), None).await;

            drop(restarted.expect("it is there").expect("it goes on"));
        }

        leave(runs, &name).await;
        fs::write(place.path("workflow/workflow.toml"), "first = 1").expect("it writes");

        let folder = place.path("runs");
        let opened = Runs::open(stage.runner(), stage, place.0.path(), &folder, nobody(), 9).await;
        let error = opened.expect_err("it is wrong").to_string();

        assert!(
            error.contains("the run flow-1 cannot be opened"),
            "{is_back}: {error}"
        );
    }
}

/// flow stopped after the journal had that the user sent the ticket to a state, and before `run.json` did. The ticket is
/// at that state once its workflow reads again, were it wrong when flow started.
#[tokio::test]
async fn a_ticket_sent_to_a_state_just_before_a_stop_is_there_with_a_wrong_workflow() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let name = add(&runs, &place, "#1", &[]).await.expect("it is added");
    let kept = place.path("runs/flow-1/run.json");
    let before = fs::read(&kept).expect("it is there");
    let restarted = runs.restart(&name, Some("Mend"), Some("The typo.")).await;

    drop(restarted.expect("it is there").expect("it stays"));
    leave(runs, &name).await;
    fs::write(&kept, before).expect("it writes");

    let file = place.path("workflow/workflow.toml");

    fs::write(&file, "first = 1").expect("it writes");

    let runs = open(&place, &stage).await;

    fs::write(&file, WORKFLOW).expect("it writes");
    let_start(&runs, &name).await;
    runs.launch().await;
    assert!(starts(&stage)[0].contains("#1 mend]"));
}

/// A ticket is sent to a state of its workflow as its files are now, which flow may have read long ago.
#[tokio::test]
async fn a_ticket_is_sent_to_a_state_that_its_workflow_has_now() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let name = add(&runs, &place, "#1", &[]).await.expect("it is added");
    let send = async |runs: &Runs<Stage, Stage>, state: &str| {
        let restarted = runs.restart(&name, Some(state), None).await;

        restarted.expect("it is there").map(drop)
    };
    let file = place.path("workflow/workflow.toml");

    fs::write(&file, WORKFLOW.replace("Read", "Check")).expect("it writes");

    let error = send(&runs, "Read").await.expect_err("it is gone");

    assert!(
        error.to_string().contains("has no state \"Read\""),
        "{error}"
    );
    send(&runs, "Check").await.expect("it is there now");

    // The ticket is there, and stays there, when flow starts again. A restart reads a workflow that was wrong too.
    fs::write(&file, "first = 1").expect("it writes");

    let runs = reopen(&place, &stage, runs).await;

    send(&runs, "Check").await.expect_err("it is wrong");
    assert!(runs.tickets()[0].problem.is_some());
    fs::write(&file, WORKFLOW.replace("Read", "Review")).expect("it writes");
    send(&runs, "Review").await.expect("it is there now");
    assert_eq!(runs.tickets()[0].problem, None);
    let_start(&runs, &name).await;
    runs.launch().await;
    assert_eq!(starts(&stage), ["[4thlabs/flow #1 read] Read."]);
}

/// The journal cannot be written when a ticket is sent to a state: the ticket is as it was, with its problem. The test runs
/// itself again in a shell that limits the size of a file, which the words of the user are over.
#[tokio::test]
async fn a_ticket_keeps_its_problem_when_the_journal_cannot_be_written() {
    const LIMITED: &str = "FLOW_TEST_LIMITED";

    if env::var_os(LIMITED).is_none() {
        let name = "tickets::a_ticket_keeps_its_problem_when_the_journal_cannot_be_written";
        // With its signal ignored, a write over the limit is an error.
        let output = std::process::Command::new("sh")
            .args([
                "-c",
                r#"trap '' XFSZ; ulimit -f 64; exec "$0" --exact "$1""#,
            ])
            .arg(env::current_exe().expect("the test"))
            .arg(name)
            .env(LIMITED, "1")
            .output()
            .expect("a shell");
        let text = String::from_utf8_lossy(&output.stdout);

        assert!(output.status.success(), "{text}");
        assert!(text.contains("1 passed"), "{text}");
        return;
    }

    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let name = add(&runs, &place, "#1", &[]).await.expect("it is added");

    let_start(&runs, &name).await;

    let file = place.path("workflow/workflow.toml");

    fs::write(&file, "first = 1").expect("it writes");

    let runs = reopen(&place, &stage, runs).await;
    let before = runs.tickets();

    assert!(before[0].problem.is_some());
    fs::write(&file, WORKFLOW).expect("it writes");

    let words = "x".repeat(200_000);
    let restarted = runs.restart(&name, Some("Read"), Some(&words)).await;

    assert!(restarted.expect("it is there").is_err());
    assert_eq!(runs.tickets(), before);
    assert_eq!(listed(&runs), Vec::<String>::new());

    // It ends, as no ticket is in the queue.
    runs.launch().await;
    assert_eq!(starts(&stage), Vec::<String>::new());
}

/// The folder of a merged run may be removed by hand, once the run is cleaned. What comes after it knows that it is
/// merged all the same.
#[tokio::test]
async fn a_merged_run_with_no_folder_is_still_merged() {
    let place = Place::new();
    let (_, runs) = board(&place).await;
    let first = start(&runs, ticket_on(&place, "#1"))
        .await
        .expect("it starts");

    end(&runs, &place, &first).await;
    merged(&runs, &first).await;

    let second = add(&runs, &place, "#2", &[&first])
        .await
        .expect("it is added");
    let third = add(&runs, &place, "#3", &[]).await.expect("it is added");
    let cleaned = runs.clean(&first).await.expect("it is there");

    fs::remove_dir_all(cleaned.expect("it is cleaned")).expect("it is there");

    // A run that is refused would have had its name: it takes nothing of it.
    let before = (runs.tickets(), kept_tickets(&place));
    let wrong = Opening {
        workflow: "none".to_owned(),
        ..ticket_on(&place, "#1")
    };

    assert!(runs.queue(wrong.clone()).await.is_err());
    assert_eq!((runs.tickets(), kept_tickets(&place)), before);
    assert!(runs.add_ticket(wrong, vec![]).await.is_err());
    assert_eq!((runs.tickets(), kept_tickets(&place)), before);

    // The ticket keeps the name that it had, alone or with another.
    for after in [vec![first.clone()], vec![first.clone(), third.clone()]] {
        let edit = TicketEdit {
            after: Some(after.clone()),
            ..TicketEdit::default()
        };
        let ticket = change(&runs, &second, edit).await.expect("it is changed");

        assert_eq!(ticket.after, after);
        assert!(!ticket.waits_for.contains(&first));
    }

    // To one that did not have it, it is no run.
    let edit = TicketEdit {
        after: Some(vec![first]),
        ..TicketEdit::default()
    };

    change(&runs, &third, edit)
        .await
        .expect_err("it is unknown");
}

/// The user says that a run is merged while it is sent back to work: whoever comes first, its new work is not merged.
#[tokio::test]
async fn a_merge_and_a_restart_of_the_same_run_have_one_outcome() {
    for merge_is_first in [true, false] {
        let place = Place::new();
        let (_, runs) = board(&place).await;
        let first = start(&runs, ticket_on(&place, "#1"))
            .await
            .expect("it starts");

        end(&runs, &place, &first).await;

        let second = add(&runs, &place, "#2", &[&first])
            .await
            .expect("it is added");

        let_start(&runs, &second).await;

        // Both wait for the run, or for each other, before one of them has it.
        let held = runs.run(&first).await.expect("it is there");
        let merge = runs.merged(&first);
        let restart = async {
            let restarted = runs.restart(&first, Some("Read"), None).await;

            restarted.expect("it is there").map(drop)
        };
        let release = async { drop(held) };
        let (merge, restart) = if merge_is_first {
            let (merge, restart, ()) = tokio::join!(biased; merge, restart, release);

            (merge, restart)
        } else {
            let (restart, merge, ()) = tokio::join!(biased; restart, merge, release);

            (merge, restart)
        };

        restart.expect("it goes on");
        assert_eq!(merge.expect("it is there").is_ok(), merge_is_first);
        assert_eq!(kept_tickets(&place)["merged"], serde_json::json!([]));
        assert_eq!(runs.tickets()[0].waits_for, [first]);
        assert_eq!(listed(&runs), ["flow-1"]);
    }
}

/// A run goes back to work while flow starts the ticket that comes after it: the ticket waits again.
#[tokio::test]
async fn a_ticket_that_waits_again_while_it_starts_does_not_start() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let first = start(&runs, ticket_on(&place, "#1"))
        .await
        .expect("it starts");

    end(&runs, &place, &first).await;
    merged(&runs, &first).await;

    let second = add(&runs, &place, "#2", &[&first])
        .await
        .expect("it is added");

    let_start(&runs, &second).await;
    starts(&stage);

    // The launch looks for the earlier runs in the files of the cleaned ones. A pipe in place of one holds it there,
    // from the moment when it is opened to be written until it is closed.
    let cleaned = place.path("runs/cleaned/flow-2");
    let pipe = cleaned.join("run.json");

    fs::create_dir_all(&cleaned).expect("a folder");

    let made = std::process::Command::new("mkfifo").arg(&pipe).status();

    assert!(made.expect("mkfifo runs").success());

    let restart = async {
        let open = move || fs::OpenOptions::new().write(true).open(pipe);
        let held = tokio::task::spawn_blocking(open).await.expect("it opens");
        let restarted = runs.restart(&first, Some("Read"), None).await;

        drop(restarted.expect("it is there").expect("it goes on"));
        drop(held.expect("the pipe"));
    };

    tokio::join!(runs.launch(), restart);
    assert_eq!(starts(&stage), ["[4thlabs/flow #1 read] Read."]);
    assert_eq!(tickets(&runs), [second]);
}

/// A move, or a return to sort, reads no workflow: one that is wrong now does not keep the user from it.
#[tokio::test]
async fn a_ticket_whose_workflow_is_wrong_is_moved_and_held() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let first = add(&runs, &place, "#1", &[]).await.expect("it is added");
    let second = add(&runs, &place, "#2", &[]).await.expect("it is added");

    let_start(&runs, &second).await;
    fs::write(place.path("workflow/workflow.toml"), "first = 1").expect("it writes");

    let edit = TicketEdit {
        to_sort: Some(true),
        after: Some(vec![first.clone()]),
        place: Some(Spot::Before(first.clone())),
        ..TicketEdit::default()
    };
    let ticket = change(&runs, &second, edit).await.expect("it is changed");

    assert!(ticket.to_sort);
    assert_eq!(ticket.waits_for, [first.as_str()]);
    assert_eq!(tickets(&runs), [second.as_str(), &first]);

    // It is read before the ticket starts.
    let edit = TicketEdit {
        to_sort: Some(false),
        ..TicketEdit::default()
    };

    assert!(change(&runs, &first, edit).await.is_err());
    runs.launch().await;
    assert_eq!(starts(&stage), Vec::<String>::new());
}

/// The new work of a run that goes on after its end is not merged, though the one before was.
#[tokio::test]
async fn a_merged_run_that_goes_on_is_merged_no_more() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let first = start(&runs, ticket_on(&place, "#1"))
        .await
        .expect("it starts");

    end(&runs, &place, &first).await;
    merged(&runs, &first).await;
    runs.set_parallel(Some(0)).await.expect("it is kept");

    let second = add(&runs, &place, "#2", &[&first])
        .await
        .expect("it is added");

    let_start(&runs, &second).await;
    assert_eq!(listed(&runs), [first.as_str(), &second]);

    // Refused, it leaves all as it was.
    let refused = runs.restart(&first, Some("Nowhere"), None).await;

    assert!(refused.expect("it is there").is_err());
    assert_eq!(kept_tickets(&place)["merged"], serde_json::json!([first]));
    assert_eq!(listed(&runs), [first.as_str(), &second]);

    // What waits for it is no longer in the queue, and a client is told.
    let mut changes = runs.changes();
    let restarted = runs.restart(&first, Some("Read"), None).await;

    drop(restarted.expect("it is there").expect("it goes on"));
    assert!(told(&mut changes).contains(&Change::Run {
        name: second.clone()
    }));
    assert_eq!(runs.tickets()[0].waits_for, [first.as_str()]);
    assert_eq!(listed(&runs), [first.as_str()]);
    runs.set_parallel(Some(2)).await.expect("it is kept");
    starts(&stage);
    runs.launch().await;
    assert_eq!(starts(&stage), ["[4thlabs/flow #1 read] Read."]);

    // Its new work is merged in its turn.
    end(&runs, &place, &first).await;
    assert_eq!(merged(&runs, &first).await, [second.as_str()]);
    runs.launch().await;
    end(&runs, &place, &second).await;

    // One that started before waits for nothing when it goes on: it is no ticket any more.
    for name in [&first, &second] {
        let restarted = runs.restart(name, Some("Read"), None).await;

        drop(restarted.expect("it is there").expect("it goes on"));
    }

    assert_eq!(listed(&runs), [first.as_str(), &second]);
    stage.calls();
    runs.launch().await;
    assert_eq!(starts(&stage).len(), 2);
}

/// A run that takes the name of an old one is not merged as the old one was.
#[tokio::test]
async fn a_name_given_again_is_not_merged() {
    let place = Place::new();
    let (_, runs) = board(&place).await;
    let first = start(&runs, ticket_on(&place, "#1"))
        .await
        .expect("it starts");

    end(&runs, &place, &first).await;
    merged(&runs, &first).await;

    let cleaned = runs.clean(&first).await.expect("it is there");

    // Its name is free once the user removed its folder by hand.
    fs::remove_dir_all(cleaned.expect("it is cleaned")).expect("it is there");

    let again = add(&runs, &place, "#1", &[]).await.expect("it is added");

    assert_eq!(again, first);
    add(&runs, &place, "#2", &[&again])
        .await
        .expect("it is added");
    assert_eq!(runs.tickets()[1].waits_for, [first]);
}

/// A creation that fails once the folder of the run holds something may leave a run there: it must still be to sort.
#[tokio::test]
async fn a_ticket_made_in_part_is_still_to_sort() {
    let place = Place::new();
    let (_, runs) = board(&place).await;
    let folder = place.path("runs/flow-1");
    // Once flow has made the folder of the run, and before it writes its file there.
    let in_the_way = async {
        while !folder.exists() {
            tokio::task::yield_now().await;
        }

        fs::create_dir(folder.join("run.json.new")).expect("a folder");
    };
    let (added, ()) = tokio::join!(biased; add(&runs, &place, "#1", &[]), in_the_way);

    assert!(added.is_err());
    assert!(folder.exists());
    assert!(runs.tickets().is_empty());
    assert_eq!(
        kept_tickets(&place)["to_sort"],
        serde_json::json!(["flow-1"])
    );
}

#[tokio::test]
async fn a_refused_change_leaves_all_as_it_was() {
    let place = Place::new();
    let (stage, runs) = board(&place).await;
    let started = start(&runs, place.opening()).await.expect("it starts");

    assert_eq!(started, "flow-12");

    for (subject, after) in [("#1", vec![]), ("#2", vec!["flow-1"])] {
        let added = add(&runs, &place, subject, &after).await;

        added.expect("it is added");
    }

    let texts = |names: &[&str]| -> Option<Vec<String>> {
        Some(names.iter().map(|&name| name.to_owned()).collect())
    };
    let with = |opening: Opening| TicketEdit {
        opening: Some(opening),
        ..TicketEdit::default()
    };
    let unbranched = place.path("unbranched");

    fs::create_dir(&unbranched).expect("a folder");
    fs::create_dir(place.path("broken")).expect("a folder");
    fs::write(place.path("broken/workflow.toml"), "first = 1").expect("it writes");

    let files = || {
        let run = fs::read_to_string(place.path("runs/flow-1/run.json"));

        (run.expect("it is there"), kept_tickets(&place))
    };
    let before = (runs.tickets(), files());
    let refused = [
        (
            TicketEdit {
                after: texts(&["flow-9"]),
                ..TicketEdit::default()
            },
            "flow has no run \"flow-9\"",
        ),
        (
            TicketEdit {
                after: texts(&["flow-2"]),
                ..TicketEdit::default()
            },
            "flow-1 waits for flow-2, which waits for flow-1",
        ),
        (
            TicketEdit {
                place: Some(Spot::Before("flow-1".to_owned())),
                ..TicketEdit::default()
            },
            "\"flow-1\" is no other ticket",
        ),
        (
            TicketEdit {
                place: Some(Spot::Before(started.clone())),
                ..TicketEdit::default()
            },
            "\"flow-12\" is no other ticket",
        ),
        // The worktree of the run at work.
        (with(place.opening()), "in this worktree already"),
        (
            with(Opening {
                worktree: Some(unbranched),
                ..place.opening()
            }),
            "git branch",
        ),
        (
            with(Opening {
                workflow: "none".to_owned(),
                ..ticket_on(&place, "#1")
            }),
            "names no workflow",
        ),
        (
            with(Opening {
                workflow: "broken".to_owned(),
                ..ticket_on(&place, "#1")
            }),
            "workflow.toml",
        ),
    ];

    for (edit, why) in refused {
        // What else it asks is not done either.
        let edit = TicketEdit {
            to_sort: Some(false),
            opening: edit.opening.or_else(|| Some(ticket_on(&place, "#7"))),
            ..edit
        };
        let error = change(&runs, "flow-1", edit).await.expect_err(why);

        assert!(error.to_string().contains(why), "{why}: {error}");
        assert_eq!((runs.tickets(), files()), before, "{why}");
    }

    // Nor does one that started change, were it in the queue again, or over.
    let refusal = async |status: &str| {
        let error = change(&runs, &started, with(ticket_on(&place, "#7"))).await;
        let error = error.expect_err(status).to_string();

        assert!(
            error.starts_with(&format!("the run is {status}: ")),
            "{error}"
        );
    };

    refusal("at work").await;
    end(&runs, &place, &started).await;
    refusal("ended").await;

    let restarted = runs.restart(&started, Some("Read"), None).await;

    drop(restarted.expect("it is there").expect("it goes on"));
    refusal("in the queue").await;
    runs.run(&started)
        .await
        .expect("it is there")
        .stop()
        .await
        .expect("it stops");
    refusal("stopped").await;

    let unknown = runs.change_ticket("flow-9", TicketEdit::default()).await;

    assert!(unknown.is_none());

    // Its workflow is read again at each change: one that is wrong now does not start.
    fs::write(place.path("workflow/workflow.toml"), "first = 1").expect("it writes");

    let edit = TicketEdit {
        to_sort: Some(false),
        ..TicketEdit::default()
    };

    assert!(change(&runs, "flow-1", edit).await.is_err());
    stage.calls();
    runs.launch().await;
    assert_eq!(starts(&stage), Vec::<String>::new());
}

/// A ticket may stay long before it starts: it names the runs of its subject that have started by then, as the one that
/// it waited for, and none that did nothing.
#[tokio::test]
async fn a_ticket_names_the_earlier_runs_once_it_starts() {
    let place = Place::new();
    let (_, runs) = board(&place).await;
    let first = add(&runs, &place, "#1", &[]).await.expect("it is added");
    let second = add(&runs, &place, "#1", &[&first])
        .await
        .expect("it is added");
    let never = add(&runs, &place, "#1", &[]).await.expect("it is added");

    let_start(&runs, &second).await;
    let_start(&runs, &first).await;
    runs.launch().await;
    assert_eq!(earlier_of(&place, &first), serde_json::json!([]));
    end(&runs, &place, &first).await;

    // The third one never starts, and is put away.
    let cleaned = runs.clean(&never).await.expect("it is there");

    cleaned.expect("it is cleaned");
    assert_eq!(merged(&runs, &first).await, [second.as_str()]);
    runs.launch().await;
    assert_eq!(earlier_of(&place, &second), serde_json::json!(["flow-1"]));
    end(&runs, &place, &second).await;

    // One that goes back to the queue keeps its own.
    let restarted = runs.restart(&first, Some("Read"), None).await;

    drop(restarted.expect("it is there").expect("it goes on"));
    runs.launch().await;
    assert_eq!(earlier_of(&place, &first), serde_json::json!([]));
}

/// The seeds of a random test: the one of `FLOW_SEED`, such as the one that a failure prints, or else `all`.
fn seeds(all: RangeInclusive<u64>) -> RangeInclusive<u64> {
    match env::var("FLOW_SEED") {
        Ok(seed) => {
            let seed = seed.parse().expect("FLOW_SEED is a number");

            seed..=seed
        }
        Err(_) => all,
    }
}

/// Where a run of the [`Model`] is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum At {
    Ticket,
    Work,
    Ended,
    /// In the queue after its end.
    Again,
    Stopped,
}

/// A run of the [`Model`].
#[derive(Debug, Clone)]
struct Item {
    name: String,
    opening: Opening,
    at: At,
    state: &'static str,
    to_sort: bool,
    after: Vec<String>,
}

/// What the runs must do, in the plainest way: the order is the one of the list.
#[derive(Debug, Default)]
struct Model {
    list: Vec<Item>,
    cleaned: Vec<String>,
    merged: Vec<String>,
    places: usize,
    /// How many subjects were given: each one is new.
    subjects: u32,
}

impl Model {
    fn item(&mut self, name: &str) -> Option<&mut Item> {
        self.list.iter_mut().find(|item| item.name == name)
    }

    fn unmerged(&self, after: &[String]) -> Vec<String> {
        let mut left = after.to_vec();

        left.retain(|name| !self.merged.contains(name));
        left
    }

    fn is_free(&self, item: &Item) -> bool {
        !item.to_sort && self.unmerged(&item.after).is_empty()
    }

    /// Whether one of `after` is `name`, or waits for it. The model has no cycle, so it ends.
    fn comes_back(&self, after: &[String], name: &str) -> bool {
        self.unmerged(after).iter().any(|other| {
            let item = self.list.iter().find(|item| item.name == *other);

            other == name || item.is_some_and(|item| self.comes_back(&item.after, name))
        })
    }

    fn knows(&self, name: &str) -> bool {
        self.cleaned.iter().any(|cleaned| cleaned == name)
            || self.list.iter().any(|item| item.name == name)
    }

    fn is_ticket(&self, name: &str) -> bool {
        let mut list = self.list.iter();

        list.any(|item| item.name == name && item.at == At::Ticket)
    }

    fn takes(&self, name: &str, edit: &TicketEdit) -> bool {
        let after = edit.after.as_deref().unwrap_or_default();
        let has_place = match &edit.place {
            Some(Spot::Before(other)) => other != name && self.is_ticket(other),
            _ => true,
        };

        self.is_ticket(name)
            && has_place
            && after.iter().all(|other| self.knows(other))
            && !self.comes_back(after, name)
    }

    fn change(&mut self, name: &str, edit: TicketEdit) {
        let at = self.list.iter().position(|item| item.name == name);
        let mut item = self.list.remove(at.expect("it is there"));

        if let Some(opening) = edit.opening {
            if opening.workflow != item.opening.workflow {
                item.state = first_of(&opening);
            }

            item.opening = opening;
        }

        item.to_sort = edit.to_sort.unwrap_or(item.to_sort);
        item.after = edit.after.map_or(item.after, once);

        let at = match edit.place {
            None => at.expect("it is there"),
            Some(Spot::Last) => self.list.len(),
            Some(Spot::Before(other)) => {
                let other = self.list.iter().position(|item| item.name == other);

                other.expect("it is there")
            }
        };

        self.list.insert(at, item);
    }

    /// The agents that a launch starts, as [`starts`] gives them.
    fn launch(&mut self) -> Vec<String> {
        let mut started = Vec::new();

        for at in 0..self.list.len() {
            let taken = self.list.iter().filter(|item| item.at == At::Work).count();
            let item = &self.list[at];
            let is_queued = item.at == At::Again || (item.at == At::Ticket && self.is_free(item));

            if taken >= self.places || !is_queued {
                continue;
            }

            let Opening { subject, brief, .. } = &item.opening;

            started.push(match item.state {
                "Write" => {
                    format!("[4thlabs/flow {subject} write] (Be brief.) Write {brief} on issue-12.")
                }
                _ => format!("[4thlabs/flow {subject} read] Read."),
            });
            self.list[at].at = At::Work;
        }

        started
    }

    fn tickets(&self) -> Vec<Ticket> {
        let tickets = self.list.iter().filter(|item| item.at == At::Ticket);

        tickets
            .map(|item| Ticket {
                name: item.name.clone(),
                run: NewRun::from(&item.opening),
                to_sort: item.to_sort,
                after: item.after.clone(),
                waits_for: self.unmerged(&item.after),
                problem: None,
            })
            .collect()
    }

    fn listed(&self) -> Vec<String> {
        let listed = self
            .list
            .iter()
            .filter(|item| item.at != At::Ticket || self.is_free(item));
        let mut names: Vec<String> = listed.map(|item| item.name.clone()).collect();

        names.sort();
        names
    }

    /// A name to draw: one of a run of the list, often; else of one cleaned, or of none.
    fn draw(&self, draw: &mut Draw) -> String {
        let names: Vec<&String> = match draw.under(10) {
            0 => self.cleaned.iter().collect(),
            _ => self.list.iter().map(|item| &item.name).collect(),
        };

        match names.len() {
            0 => "nobody".to_owned(),
            n => names[draw.under(n as u64) as usize].clone(),
        }
    }

    fn draw_after(&self, draw: &mut Draw) -> Vec<String> {
        (0..draw.under(3)).map(|_| self.draw(draw)).collect()
    }

    /// What a run works on, whose subject no other one has.
    fn draw_opening(&mut self, place: &Place, draw: &mut Draw) -> Opening {
        self.subjects += 1;

        let workflow = ["workflow", "other"][draw.under(2) as usize];

        Opening {
            workflow: workflow.to_owned(),
            brief: format!("brief {}", self.subjects).parse().expect("a brief"),
            ..ticket_on(place, &format!("#{}", self.subjects))
        }
    }

    fn draw_edit(&mut self, place: &Place, draw: &mut Draw) -> TicketEdit {
        let mut edit = TicketEdit::default();

        // One kind of change, or several at once.
        for _ in 0..=draw.under(3) {
            match draw.under(4) {
                0 => edit.opening = Some(self.draw_opening(place, draw)),
                1 => edit.to_sort = Some(draw.under(4) == 0),
                2 => edit.after = Some(self.draw_after(draw)),
                _ => {
                    edit.place = Some(match draw.under(4) {
                        0 => Spot::Last,
                        _ => Spot::Before(self.draw(draw)),
                    });
                }
            }
        }

        edit
    }
}

fn first_of(opening: &Opening) -> &'static str {
    match opening.workflow.as_str() {
        "other" => "Read",
        _ => "Write",
    }
}

/// `names`, each one once.
fn once(names: Vec<String>) -> Vec<String> {
    let mut once = Vec::new();

    for name in names {
        if !once.contains(&name) {
            once.push(name);
        }
    }

    once
}

/// Random steps on the runs and on a [`Model`], which stay the same after each one. A failure prints its seed and its
/// steps: `FLOW_SEED=<seed>` takes that one only.
#[tokio::test]
async fn the_tickets_do_as_a_small_model() {
    for seed in seeds(1..=15) {
        println!("seed {seed}, run again with FLOW_SEED={seed}");

        let place = Place::new();
        let mut draw = Draw::new(seed);
        let mut model = Model {
            places: 2,
            ..Model::default()
        };
        let (stage, mut runs) = board(&place).await;

        other_workflow(&place, "Read");
        runs.set_parallel(Some(2)).await.expect("it is kept");

        for _ in 0..60 {
            runs = step(&place, &stage, runs, &mut model, &mut draw).await;
            assert_eq!(runs.tickets(), model.tickets());
            assert_eq!(listed(&runs), model.listed());
        }
    }
}

/// Does one step that `draw` gives on `runs` and on `model`, and checks that both take it or refuse it.
async fn step(
    place: &Place,
    stage: &Stage,
    runs: Runs<Stage, Stage>,
    model: &mut Model,
    draw: &mut Draw,
) -> Runs<Stage, Stage> {
    let name = model.draw(draw);
    let at = model.item(&name).map(|item| item.at);

    match draw.under(20) {
        0 => {
            let opening = model.draw_opening(place, draw);

            println!("queue {}", opening.subject);

            let (name, _) = runs.queue(opening.clone()).await.expect("it is queued");

            model.list.push(Item {
                name,
                at: At::Ticket,
                state: first_of(&opening),
                opening,
                to_sort: false,
                after: Vec::new(),
            });
        }
        1..=4 => {
            let (opening, after) = (model.draw_opening(place, draw), model.draw_after(draw));

            println!("add {} after {after:?}", opening.subject);

            let added = runs.add_ticket(opening.clone(), after.clone()).await;

            assert_eq!(added.is_ok(), after.iter().all(|name| model.knows(name)));

            if let Ok(added) = added {
                model.list.push(Item {
                    name: added.name,
                    at: At::Ticket,
                    state: first_of(&opening),
                    opening,
                    to_sort: true,
                    after: once(after),
                });
            }
        }
        5..=10 => {
            let edit = model.draw_edit(place, draw);

            println!("change {name}: {edit:?}");

            let changed = runs.change_ticket(&name, edit.clone()).await;

            assert_eq!(changed.is_some(), at.is_some());

            let changed = changed.and_then(Result::ok);

            assert_eq!(changed.is_some(), model.takes(&name, &edit), "{changed:?}");

            if let Some(changed) = changed {
                model.change(&name, edit);
                assert!(model.tickets().contains(&changed), "{changed:?}");
            }
        }
        11 => {
            println!("stop {name}");

            if let Some(mut run) = runs.run(&name).await {
                let is_over = matches!(at, Some(At::Ended | At::Stopped));

                assert_eq!(run.stop().await.is_err(), is_over);
            }

            if let Some(item) = model.item(&name).filter(|item| item.at != At::Ended) {
                item.at = At::Stopped;
            }
        }
        12 | 13 => {
            println!("merged {name}");

            let said = runs.merged(&name).await;
            let is_over = match at {
                Some(at) => matches!(at, At::Ended | At::Stopped),
                None => model.knows(&name),
            };

            assert_eq!(said.is_some(), model.knows(&name));

            let freed = said.and_then(Result::ok);

            assert_eq!(freed.is_some(), is_over);

            if let Some(freed) = freed {
                let before = model.listed();

                model.merged.push(name);

                let mut after = model.listed();

                after.retain(|name| !before.contains(name));
                assert_eq!(freed, after);
            }
        }
        14 => {
            println!("clean {name}");

            let cleaned = runs.clean(&name).await;

            assert_eq!(cleaned.is_some(), at.is_some());

            let is_taken = !matches!(at, None | Some(At::Work | At::Again));

            assert_eq!(cleaned.is_some_and(|cleaned| cleaned.is_ok()), is_taken);

            if is_taken {
                model.list.retain(|item| item.name != name);
                model.cleaned.push(name);
            }
        }
        15 => {
            model.places = draw.under(4) as usize;
            println!("{} places", model.places);

            let count = Some(model.places as u32);

            runs.set_parallel(count).await.expect("it is kept");
        }
        // A run at work goes to its end, or one that ended goes back to the queue, or is refused.
        16 | 17 => {
            let found = model.list.iter_mut();
            let mut found: Vec<&mut Item> = found
                .filter(|item| matches!(item.at, At::Work | At::Ended))
                .collect();

            if !found.is_empty() {
                let item = found.swap_remove(draw.under(found.len() as u64) as usize);

                println!("{} goes on from {:?}", item.name, item.at);

                if item.at == At::Work {
                    end(&runs, place, &item.name).await;
                    item.at = At::Ended;
                } else {
                    let state = ["Read", "Nowhere"][draw.under(4) as usize / 3];
                    let restarted = runs.restart(&item.name, Some(state), None).await;
                    let restarted = restarted.expect("it is there").map(drop);

                    assert_eq!(restarted.is_ok(), state == "Read");

                    // Its new work is not merged.
                    if restarted.is_ok() {
                        (item.at, item.state) = (At::Again, "Read");

                        let name = item.name.clone();

                        model.merged.retain(|merged| *merged != name);
                    }
                }
            }
        }
        18 => {
            println!("flow starts again");

            return reopen(place, stage, runs).await;
        }
        _ => {
            println!("launch");
            starts(stage);
            runs.launch().await;
            assert_eq!(starts(stage), model.launch());
        }
    }

    runs
}

/// A change of a ticket that comes while the queue starts it is kept whole, and the run starts with it or not at all;
/// or it finds the run started, and changes nothing.
#[tokio::test]
async fn a_change_and_a_launch_of_the_same_ticket_have_one_outcome() {
    for seed in seeds(1..=60) {
        println!("seed {seed}, run again with FLOW_SEED={seed}");

        let place = Place::new();
        let (stage, runs) = board(&place).await;
        // It is looked at after the ticket when flow picks a run: held, it keeps the launch between the look at the
        // ticket and its start.
        let last = add(&runs, &place, "z", &[]).await.expect("it is added");
        let (name, held) = runs
            .queue(ticket_on(&place, "#1"))
            .await
            .expect("it is queued");

        drop(held);

        let mut draw = Draw::new(seed);
        let brief = (draw.under(2) == 0).then_some("changed");
        let mut edit = TicketEdit {
            opening: brief.map(|brief| Opening {
                brief: brief.parse().expect("a brief"),
                ..ticket_on(&place, "#1")
            }),
            ..TicketEdit::default()
        };

        match draw.under(3) {
            0 => edit.to_sort = Some(true),
            1 => edit.after = Some(vec![last.clone()]),
            _ => edit.place = Some(Spot::Last),
        }

        let holds = edit.place.is_none();

        println!("{edit:?}");

        // The change comes once the agent starts, or while the launch is held before it, for long or not.
        let way = draw.under(4);
        let turns = draw.under(300);
        let changed = match way {
            0 => {
                stage.scene.lock().expect("the scene").is_slow = true;

                let late = async {
                    stage.begins.notified().await;

                    tokio::join!(biased; change(&runs, &name, edit), async {
                        stage.scene.lock().expect("the scene").is_slow = false;
                        stage.goes_on.notify_one();
                    })
                    .0
                };

                tokio::join!(biased; runs.launch(), late).1
            }
            _ => {
                let held = runs.run(&last).await.expect("it is there");
                let released = async {
                    for _ in 0..turns {
                        tokio::task::yield_now().await;
                    }

                    drop(held);
                };

                if way == 1 {
                    // The whole change comes between the pick and the start.
                    let early = async {
                        let changed = change(&runs, &name, edit).await;

                        released.await;
                        changed
                    };

                    tokio::join!(biased; runs.launch(), early).1
                } else {
                    tokio::join!(biased; runs.launch(), change(&runs, &name, edit), released).1
                }
            }
        };
        let started = starts(&stage);
        let prompt =
            |brief: &str| format!("[4thlabs/flow #1 write] (Be brief.) Write {brief} on issue-12.");
        let shown = runs
            .tickets()
            .into_iter()
            .find(|ticket| ticket.name == name);

        match changed {
            Ok(ticket) if holds => {
                assert_eq!(started, Vec::<String>::new(), "it is not free");
                assert_eq!(shown, Some(ticket));
            }
            Ok(_) => assert_eq!(started, [prompt(brief.unwrap_or("#12"))]),
            Err(error) => {
                assert!(way != 1, "it came first: {error}");
                assert!(error.to_string().starts_with("the run is at work: "));
                assert_eq!(started, [prompt("#12")]);

                let kept = kept_tickets(&place);

                assert_eq!(kept["to_sort"], serde_json::json!([last]));
                assert_eq!(kept["after"], serde_json::json!({}));
                assert_eq!(kept["order"], serde_json::json!([]));
            }
        }

        // A launch that ended leaves no ticket that may start.
        assert_eq!(tickets(&runs).contains(&name), started.is_empty());
    }
}
