//! Runs the program, with a made-up `orca`, and calls its tools as an agent and as the maintainer.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use flow_api::{
    Agents, Api, ApiClient, Change, Look as _, Page, Parallel, RUN, RunDetail, Runs as _, Status,
    Theme,
};
use flow_core::journal::BUDGET;
use flow_server::Settings;
use futures_util::{Stream, StreamExt};
use quoll::client::{self, Followed};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use place::{Caller, Flow, Place, WORKFLOW, made_token};

mod place;

#[tokio::test]
async fn an_issue_goes_through_its_workflow_by_the_tools() {
    let place = Place::new();
    let mut flow = place.serve().await;
    let agent = Caller::Agent(Some(("flow-12", "1-write")));
    let run = json!({"run": "flow-12"});
    let new = json!({"body": {
        "workflow": "small", "repo": "4thlabs/flow", "subject": "#12", "brief": "#12", "worktree": place.path("worktree"),
    }});

    // An agent cannot answer its own question, nor stop a run.
    assert_eq!(flow.tools(agent).await, ["task_journal", "task_report"]);
    assert_eq!(
        flow.tools(Caller::Maintainer).await,
        [
            "runs_join",
            "runs_parallel",
            "runs_set_parallel",
            "runs_list",
            "runs_start",
            "runs_show",
            "runs_clean",
            "runs_journal",
            "runs_merged",
            "runs_restart",
            "runs_say",
            "runs_stop",
            "runs_tickets",
            "runs_add_ticket",
            "runs_change_ticket",
            "workflows_list",
            "workflows_show"
        ]
    );

    assert_eq!(
        flow.call(Caller::Maintainer, "workflows_list", json!({}))
            .await,
        Ok(json!([{
            "name": "small", "description": "Writes, then reads.",
            "figures": {"states": 3, "agents": 1, "asked": 0},
        }]))
    );

    // The instruction goes in the brief, not in the subject.
    let mut long = new.clone();

    long["body"]["subject"] = json!("Fix the login\nand its tests");
    let refused = flow
        .call(Caller::Maintainer, "runs_start", long)
        .await
        .expect_err("a subject of two lines");

    assert!(refused.contains("the subject is one line"), "{refused}");

    // Every problem at once: the subject, the title and the brief.
    let mut wrong = new.clone();

    wrong["body"]["subject"] = json!(" ");
    wrong["body"]["title"] = json!("x".repeat(101));
    wrong["body"]["brief"] = json!("");

    let refused = flow
        .call(Caller::Maintainer, "runs_start", wrong)
        .await
        .expect_err("three problems");

    for problem in [
        "the subject is empty",
        "the title has 101 characters, and 100 at most",
        "the brief is empty",
    ] {
        assert!(refused.contains(problem), "{refused}");
    }

    let started = flow
        .call(Caller::Maintainer, "runs_start", new.clone())
        .await;

    let started = started.expect("it is taken");

    assert_eq!(started["status"], "queued");
    // A run with no title says none.
    assert!(started.get("title").is_none(), "{started}");

    while flow.show().await["run"]["status"] == "queued" {}

    assert_eq!(flow.show().await["run"]["status"], "working");

    // The number of runs at once changes with flow running.
    for (tool, count, expected) in [
        (
            "runs_parallel",
            json!({}),
            json!({"count": 1, "default": 1}),
        ),
        (
            "runs_set_parallel",
            json!({"count": 4}),
            json!({"count": 4, "default": 1}),
        ),
        (
            "runs_set_parallel",
            json!({}),
            json!({"count": 1, "default": 1}),
        ),
    ] {
        assert_eq!(
            flow.call(Caller::Maintainer, tool, count).await,
            Ok(expected),
            "{tool}"
        );
    }

    // The agent has its prompt, and where to report.
    let calls = fs::read_to_string(place.path("worktree/calls")).expect("the calls of orca");
    let prompt = fs::read_to_string(place.path("runs/flow-12/prompts/1-write.md"));

    assert!(
        calls.contains(&format!("{}/agent/mcp", flow.url)),
        "{calls}"
    );
    assert!(calls.contains(r#""X-Flow-Run":"flow-12""#), "{calls}");
    assert!(
        calls.contains(r#""X-Flow-Conversation":"1-write""#),
        "{calls}"
    );
    assert_eq!(prompt.expect("the prompt"), "Write #12 in French.");

    // No second run in the same worktree.
    let error = flow
        .call(Caller::Maintainer, "runs_start", new)
        .await
        .expect_err("twice");

    assert!(
        error.contains("flow-12 is in this worktree already"),
        "{error}"
    );

    // A wrong report says what to mend.
    let wrong = place.report("read", "done", json!([]));
    let error = flow
        .call(agent, "task_report", wrong)
        .await
        .expect_err("another task");

    assert!(error.contains("write"), "{error}");

    let nobody = place.report("write", "done", json!([]));

    flow.call(
        Caller::Agent(Some(("flow-13", "1-write"))),
        "task_report",
        nobody.clone(),
    )
    .await
    .expect_err("no such run");

    let error = flow
        .call(
            Caller::Agent(Some(("flow-12", "2-read"))),
            "task_report",
            nobody.clone(),
        )
        .await
        .expect_err("another conversation");

    assert!(
        error.contains("the run is not at the task of this conversation"),
        "{error}"
    );

    // The run is no argument of a tool: the model cannot say it, even by mistake.
    let list = flow.ask(agent, "tools/list", json!({})).await;
    let says_its_run = json!({RUN: "flow-12", "body": nobody["body"]});
    let arguments = |name| {
        let tools = list["tools"].as_array().expect("tools");
        let tool = tools.iter().find(|tool| tool["name"] == name);
        let properties = tool.expect("the tool")["inputSchema"]["properties"].as_object();

        properties
            .expect("its arguments")
            .keys()
            .cloned()
            .collect::<Vec<_>>()
    };

    // `run` of `task_journal` names a run to read: the report goes to the agent's own run alone.
    assert_eq!(arguments("task_report"), ["body"]);
    assert_eq!(arguments("task_journal"), ["from", "points", "run", "to"]);

    // `points` is a list of kinds, for the agent and for the maintainer.
    let maintainer = flow.ask(Caller::Maintainer, "tools/list", json!({})).await;

    for (list, name) in [(&list, "task_journal"), (&maintainer, "runs_journal")] {
        let tools = list["tools"].as_array().expect("tools");
        let tool = tools.iter().find(|tool| tool["name"] == name);
        let points = &tool.expect("the tool")["inputSchema"]["properties"]["points"];

        assert_eq!(points["type"], "array", "{name}: {points}");
        assert_eq!(points["items"]["type"], "string", "{name}: {points}");
    }

    let error = flow
        .call(Caller::Agent(None), "task_report", says_its_run)
        .await
        .expect_err("no run");

    assert!(error.contains("no header `X-Flow-Run`"), "{error}");

    // A question, and its answer. A report that asks is kept as the agent gave it: flow gives no id in it.
    let points = json!([
        {"kind": "question", "text": "Which one?", "options": ["a", "b"]},
        {"kind": "finding", "text": "x"},
    ]);
    let asks = place.report("write", "needs_decision", points);

    assert_eq!(
        flow.call(agent, "task_report", asks).await,
        Ok(json!(
            "flow has your report. Stop here: a message comes if there is more to do."
        ))
    );

    let shown = flow.show().await;

    assert_eq!(shown["run"]["status"], "asking");
    assert_eq!(shown["last_report"]["points"][0]["text"], "Which one?");
    assert_eq!(shown["last_report"]["points"][1]["id"], Value::Null);

    // A session that joins gets the question that waits.
    let session = json!({"body": place.path("session")});

    fs::create_dir(place.path("session")).expect("a folder");

    let waiting = flow.call(Caller::Maintainer, "runs_join", session).await;
    let mail = fs::read_to_string(place.path("session/calls")).expect("the calls of orca");

    assert_eq!(waiting.expect("it joins"), json!(["flow-12"]));
    assert!(mail.contains("asks:\n\nWhich one?\n- a\n- b\n"), "{mail}");

    // It ends its turn to wait for the answer: nothing to tell it.
    let over = json!({
        "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "I asked.",
        "background_tasks": [], "session_crons": [],
    });

    assert_eq!(
        flow.turn("flow-12", "1-write", over.clone()).await,
        (200, json!({}))
    );

    let answer = json!({"run": "flow-12", "body": "a"});
    let said = flow
        .call(Caller::Maintainer, "runs_say", answer)
        .await
        .expect("it is sent");

    assert_eq!(said["status"], "working");

    // It ends its turn while a command of it runs, then for good with no report.
    let mut waits = over.clone();

    waits["background_tasks"] = json!([{"id": "b1", "type": "shell", "status": "running"}]);
    assert_eq!(
        flow.turn("flow-12", "1-write", waits).await,
        (200, json!({}))
    );
    assert_eq!(flow.turn("flow-13", "1-write", over.clone()).await.0, 404);

    let (_, told) = flow.turn("flow-12", "1-write", over).await;

    assert_eq!(told["decision"], "block");
    assert!(
        told["reason"]
            .as_str()
            .is_some_and(|reason| reason.contains("`task_report`")),
        "{told}"
    );

    // flow gives the ids of the new findings of the report that ends the task, and says them.
    let points = json!([
        {"kind": "finding", "text": "x"},
        {"kind": "finding", "text": "y"},
    ]);
    let done = place.report("write", "done", points);

    assert_eq!(
        flow.call(agent, "task_report", done).await,
        Ok(json!(
            "flow has your report. Stop here: a message comes if there is more to do. flow gave the ids: F1 \
             (point 1), F2 (point 2)."
        ))
    );
    assert_eq!(flow.show().await["last_report"]["points"][1]["id"], "F2");

    // The run goes on once the agent has its answer, and is read meanwhile. flow stops once the start has ended: a stop
    // during the start would leave the run held.
    has_given(&place, "flow-12", "Read").await;

    // flow stops, and finds its run again. Its agent ended its turn meanwhile, and is asked for its report.
    flow.program.kill().await.expect("it stops");
    fs::write(
        place.path("worktree/agent-list.json"),
        r#"{"result": {"agents": [{"paneKey": "pane", "state": "done", "lastAssistantMessage": "ok"}]}}"#,
    )
    .expect("it writes");

    let calls = || fs::read_to_string(place.path("worktree/calls")).expect("the calls of orca");

    assert!(!calls().contains("flow has no report"));

    let flow = place.serve().await;

    while !calls().contains("--text=You stopped, and flow has no report") {}

    let listed = flow
        .call(Caller::Maintainer, "runs_list", json!({}))
        .await
        .expect("the runs");

    assert_eq!(listed[0]["name"], "flow-12");
    assert_eq!(listed[0]["state"], "Read");

    let cut = json!({
        "hook_event_name": "StopFailure", "error": "rate_limit", "error_details": "429 Too Many Requests",
    });

    assert_eq!(flow.turn("flow-12", "4-read", cut).await, (200, json!({})));
    assert_eq!(
        flow.show().await["run"]["status"]["paused"]["why"],
        "the agent of read was cut: rate_limit: 429 Too Many Requests"
    );

    // The maintainer sends it back, with their words, which the journal keeps.
    let back = json!({"run": "flow-12", "state": "Write", "body": "Write it again."});
    let sent = flow
        .call(Caller::Maintainer, "runs_restart", back)
        .await
        .expect("it goes on");
    let journal = fs::read_to_string(place.path("runs/flow-12/journal.jsonl"));

    assert_eq!(
        (&sent["state"], &sent["status"]),
        (&json!("Write"), &json!("working"))
    );
    let journal = journal.expect("the journal");
    let last = journal.lines().last().expect("an entry");
    let mut last: Value = serde_json::from_str(last).expect("JSON");

    assert!(last["at"].is_string(), "{last}");
    last.as_object_mut().expect("an object").remove("at");
    assert_eq!(
        last,
        json!({"n": last["n"], "from": "maintainer", "state": "Write", "words": "Write it again."})
    );

    // Its journal, as flow wrote it, with the time of each entry: its index, then whole entries.
    let index = flow
        .call(Caller::Maintainer, "runs_journal", run.clone())
        .await
        .expect("the index");
    let whole = json!({"run": "flow-12", "to": 999});
    let entries = flow
        .call(Caller::Maintainer, "runs_journal", whole.clone())
        .await
        .expect("the journal");
    let written: Vec<Value> = journal
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON"))
        .collect();
    let lines = index["index"].as_array().expect("an index");
    let entries = entries["entries"].as_array().expect("a list");

    assert_eq!(lines.len(), written.len());
    assert_eq!(index["next"], Value::Null);
    assert_eq!(*entries, written);
    assert!(
        entries.iter().all(|entry| entry["at"].is_string()),
        "{entries:?}"
    );

    let words = json!({"run": "flow-12", "body": "x"});
    let error = flow
        .call(Caller::Maintainer, "runs_restart", words)
        .await
        .expect_err("no state");

    assert!(error.contains("words go with a state"), "{error}");

    let stopped = flow
        .call(Caller::Maintainer, "runs_stop", run.clone())
        .await
        .expect("it stops");

    assert_eq!(stopped["status"], "stopped");

    let error = flow
        .call(Caller::Maintainer, "runs_restart", run)
        .await
        .expect_err("it is over");

    assert!(error.contains("the run is stopped"), "{error}");

    let back = json!({"run": "flow-12", "state": "Read"});
    let error = flow
        .call(Caller::Maintainer, "runs_restart", back)
        .await
        .expect_err("it is stopped");

    assert!(error.contains("a stopped run does not go on"), "{error}");

    // The maintainer is done with it.
    let run = json!({"run": "flow-12"});
    let cleaned = flow
        .call(Caller::Maintainer, "runs_clean", run.clone())
        .await
        .expect("it is cleaned");

    assert!(
        cleaned
            .as_str()
            .is_some_and(|folder| folder.ends_with("cleaned/flow-12")),
        "{cleaned}"
    );

    let listed = flow
        .call(Caller::Maintainer, "runs_list", json!({}))
        .await
        .expect("the runs");

    assert_eq!(listed, json!([]));

    // Its journal is still read, from `cleaned/`, and with the points of a kind only.
    let cleaned = flow
        .call(Caller::Maintainer, "runs_journal", whole)
        .await
        .expect("the journal of a cleaned run");

    assert_eq!(cleaned["entries"].as_array(), Some(entries));

    let questions = json!({"run": "flow-12", "points": ["question"]});
    let questions = flow
        .call(Caller::Maintainer, "runs_journal", questions)
        .await
        .expect("the questions");
    let reports = questions["entries"].as_array().expect("a list");

    assert!(!reports.is_empty(), "{questions}");

    // A lone text is a list of one kind, and a kind with a comma is refused.
    let lone = json!({"run": "flow-12", "points": "question"});

    assert_eq!(
        flow.call(Caller::Maintainer, "runs_journal", lone).await,
        Ok(questions.clone())
    );

    let joined = json!({"run": "flow-12", "points": "question,finding"});
    let error = flow
        .call(Caller::Maintainer, "runs_journal", joined)
        .await
        .expect_err("a comma");

    assert!(error.contains("Give each kind apart"), "{error}");
    assert!(reports.iter().all(|entry| {
        let points = entry["report"]["points"].as_array().expect("points");

        !points.is_empty() && points.iter().all(|point| point["kind"] == "question")
    }));

    let unknown = json!({"run": "flow-99"});
    let error = flow
        .call(Caller::Maintainer, "runs_journal", unknown)
        .await
        .expect_err("no run");

    assert!(error.contains("flow has no run"), "{error}");

    flow.call(Caller::Maintainer, "runs_clean", run)
        .await
        .expect_err("it is gone");
}

/// Adds to the journal of the run `name` a report of `write` for each of `summaries`, as flow would have kept them: the
/// run has seen them, and does not act on them. Each has a finding, the entry `n` that is a multiple of 3 a question
/// before it, and the one that is a multiple of 5 a note only.
fn add_reports(place: &Place, name: &str, summaries: &[String]) {
    let file = place.path(&format!("runs/{name}/journal.jsonl"));
    let mut journal = fs::read_to_string(&file).unwrap_or_default();
    let mut n = journal.lines().count();

    let point = |kind: &str, n: usize| json!({"kind": kind, "text": format!("{kind} of {n}")});
    let points = |n: usize| match (n % 3, n % 5) {
        (_, 0) => json!([point("note", n)]),
        (0, _) => json!([point("question", n), point("finding", n)]),
        _ => json!([point("finding", n)]),
    };

    for summary in summaries {
        n += 1;

        let entry = json!({
            "n": n, "from": "writer", "at": "2026-12-23T10:04:05Z",
            "report": {
                "task": "write", "outcome": "needs_decision", "head": "3e03", "summary": summary,
                "points": points(n),
            },
        });

        journal += &format!("{entry}\n");
    }

    fs::write(&file, journal).expect("it writes");

    let kept = place.path(&format!("runs/{name}/run.json"));
    let mut run: Value =
        serde_json::from_str(&fs::read_to_string(&kept).expect("the run")).expect("JSON");

    run["seen"] = json!(n);
    fs::write(&kept, run.to_string()).expect("it writes");
}

/// Every part that the tool `tool` gives to `caller` with `arguments`, from the first, by following `next`.
async fn parts(flow: &Flow, caller: Caller<'_>, tool: &str, mut arguments: Value) -> Vec<Value> {
    let mut parts = Vec::new();

    loop {
        let part = flow
            .call(caller, tool, arguments.clone())
            .await
            .expect("a part");
        let next = part["next"].clone();

        parts.push(part);

        if next.is_null() {
            return parts;
        }

        arguments["from"] = next;
    }
}

/// A run keeps the title that who started it gave, trimmed, through a restart of flow.
#[tokio::test]
async fn a_run_keeps_the_title_it_was_given() {
    let place = Place::new();
    let mut flow = place.serve().await;
    let new = json!({"body": {
        "workflow": "small", "repo": "4thlabs/flow", "subject": "#12", "title": " The login, fixed ",
        "brief": "#12", "worktree": place.path("worktree"),
    }});
    let started = flow
        .call(Caller::Maintainer, "runs_start", new)
        .await
        .expect("it is taken");

    assert_eq!(started["title"], "The login, fixed");

    // It is in the file of the run, which flow reads again at its next start.
    flow.program.kill().await.expect("it stops");

    let flow = place.serve().await;
    let runs = flow
        .call(Caller::Maintainer, "runs_list", json!({}))
        .await
        .expect("the runs");

    assert_eq!(runs[0]["title"], "The login, fixed");
}

/// The lead of the issue lost its conversation, and its run has a journal over the 120 KiB of a prompt.
#[tokio::test]
async fn an_agent_reads_the_journal_of_its_own_run_in_parts() {
    let place = Place::new();
    let settings = fs::read_to_string(place.path("flow.toml")).expect("the settings");

    fs::write(
        place.path("flow.toml"),
        settings.replace("parallel  = 1", "parallel  = 2"),
    )
    .expect("it writes");
    fs::create_dir(place.path("other")).expect("a folder");
    place.repository("other");

    let mut flow = place.serve().await;

    for (subject, worktree) in [("#12", "worktree"), ("#13", "other")] {
        let new = json!({"body": {
            "workflow": "small", "repo": "4thlabs/flow", "subject": subject, "brief": subject,
            "worktree": place.path(worktree),
        }});

        flow.call(Caller::Maintainer, "runs_start", new)
            .await
            .expect("it is taken");
    }

    for name in ["flow-12", "flow-13"] {
        let run = json!({"run": name});

        while flow
            .call(Caller::Maintainer, "runs_show", run.clone())
            .await
            .expect("the run")["run"]["status"]
            == "queued"
        {}
    }

    // flow keeps them while it is stopped: long reports for one, a short one for the other, and one alone over the
    // budget.
    flow.program.kill().await.expect("it stops");

    let mut long: Vec<String> = (1..=40)
        .map(|n| format!("Report {n} of flow-12.\n{}", "x".repeat(4000)))
        .collect();

    long.insert(20, format!("The big one.\n{}", "y".repeat(BUDGET + 1)));
    add_reports(&place, "flow-12", &long);
    add_reports(&place, "flow-13", &["Report of flow-13.".to_owned()]);

    let journal =
        fs::read_to_string(place.path("runs/flow-12/journal.jsonl")).expect("the journal");
    let written: Vec<Value> = journal
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON"))
        .collect();

    assert!(journal.len() > 120 * 1024, "{}", journal.len());

    let flow = place.serve().await;
    let agent = Caller::Agent(Some(("flow-12", "1-lead")));
    let size = |part: &Value| part.to_string().len();

    // The index, with no argument.
    let index = parts(&flow, agent, "task_journal", json!({})).await;
    let lines: Vec<&Value> = index
        .iter()
        .flat_map(|part| part["index"].as_array().expect("an index"))
        .collect();

    assert!(index.iter().all(|part| size(part) <= BUDGET));
    assert_eq!(lines.len(), written.len());
    assert!(
        lines
            .iter()
            .zip(&written)
            .all(|(line, entry)| line["n"] == entry["n"])
    );
    assert_eq!(lines[0]["first"], "Report 1 of flow-12.");
    assert_eq!(lines[0]["task"], "write");
    assert_eq!(lines[0]["outcome"], "needs_decision");

    // Then whole entries: each part within the budget, but for the big one, alone.
    let last = written.len();
    let whole = parts(&flow, agent, "task_journal", json!({"to": last})).await;
    let entries: Vec<Value> = whole
        .iter()
        .flat_map(|part| part["entries"].as_array().expect("entries").clone())
        .collect();

    assert!(whole.len() > 4, "{}", whole.len());
    assert_eq!(entries, written);

    for part in &whole {
        let count = part["entries"].as_array().map_or(0, Vec::len);

        assert!(
            size(part) <= BUDGET || count == 1,
            "{count}: {}",
            size(part)
        );
    }

    assert!(whole.iter().any(|part| size(part) > BUDGET));

    // The user reads it in the same parts.
    for (arguments, expected) in [
        (json!({"run": "flow-12"}), &index),
        (json!({"run": "flow-12", "to": last}), &whole),
    ] {
        let theirs = parts(&flow, Caller::Maintainer, "runs_journal", arguments).await;

        assert_eq!(theirs, *expected);
    }

    // A kind of point, within a range.
    let findings = flow
        .call(
            agent,
            "task_journal",
            json!({"from": 1, "to": 2, "points": ["finding"]}),
        )
        .await
        .expect("the findings");

    assert_eq!(findings, json!({"entries": [written[0], written[1]]}));

    // A lone text is a list of one kind, as a prompt may write it, and a kind with a comma is refused.
    let lone = flow
        .call(
            agent,
            "task_journal",
            json!({"from": 1, "to": 2, "points": "finding"}),
        )
        .await;

    assert_eq!(lone, Ok(findings));

    let error = flow
        .call(agent, "task_journal", json!({"points": "question,finding"}))
        .await
        .expect_err("a comma");

    assert!(error.contains("Give each kind apart"), "{error}");

    // Two kinds, over several parts: each entry once, with its points in their order, and none with a note only.
    let two = parts(
        &flow,
        agent,
        "task_journal",
        json!({"points": ["question", "finding"]}),
    )
    .await;
    let entries: Vec<Value> = two
        .iter()
        .flat_map(|part| part["entries"].as_array().expect("entries").clone())
        .collect();
    let expected: Vec<Value> = written
        .iter()
        .filter(|entry| entry["n"].as_u64().is_some_and(|n| n % 5 != 0))
        .cloned()
        .collect();

    assert!(two.len() > 2, "{}", two.len());
    assert!(
        expected
            .iter()
            .any(|entry| entry["report"]["points"][1]["kind"] == "finding")
    );
    assert_eq!(entries, expected);

    // The other run gives its own journal.
    let other = Caller::Agent(Some(("flow-13", "1-lead")));
    let its = flow
        .call(other, "task_journal", json!({"to": 99}))
        .await
        .expect("its journal");
    let its_journal =
        fs::read_to_string(place.path("runs/flow-13/journal.jsonl")).expect("the journal");
    let its_written: Vec<Value> = its_journal
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON"))
        .collect();

    assert_eq!(its, json!({"entries": its_written}));

    let error = flow
        .call(
            Caller::Agent(Some(("flow-99", "1-lead"))),
            "task_journal",
            json!({}),
        )
        .await
        .expect_err("no such run");

    assert!(error.contains("flow has no run"), "{error}");

    let error = flow
        .call(Caller::Agent(None), "task_journal", json!({}))
        .await
        .expect_err("no run");

    assert!(error.contains("no header `X-Flow-Run`"), "{error}");
}

/// The entries of the journal of a run, as flow wrote them, in the folder `folder` of the runs.
fn written(place: &Place, folder: &str) -> Vec<Value> {
    let journal = fs::read_to_string(place.path(&format!("runs/{folder}/journal.jsonl")));

    journal
        .expect("the journal")
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON"))
        .collect()
}

/// What the file `run.json` of the run `name` keeps.
fn kept(place: &Place, name: &str) -> Value {
    let file = place.path(&format!("runs/{name}/run.json"));
    let text = fs::read_to_string(file).expect("its file");

    serde_json::from_str(&text).expect("JSON")
}

/// Waits until the agent of the run `name` has its task at `state`: its file says so once the start has ended, and holds
/// the run while it is under way.
async fn has_given(place: &Place, name: &str, state: &str) {
    loop {
        let kept = kept(place, name);

        if kept["state"] == state && kept["status"] == "working" && kept["given"] == true {
            return;
        }

        tokio::task::yield_now().await;
    }
}

/// Waits until the run `name` is in the state `state`, with the status `status`.
async fn wait_for(flow: &Flow, name: &str, state: &str, status: &str) {
    loop {
        let run = json!({"run": name});
        let shown = flow
            .call(Caller::Maintainer, "runs_show", run)
            .await
            .expect("the run");

        if shown["run"]["state"] == state && shown["run"]["status"] == status {
            return;
        }
    }
}

/// A run that sends a prompt to an agent whose turn gave a report holds its lock until that turn ends, up to 20 s: the
/// list and the view of the runs never wait for it. They show the run as it is, while its file holds it as a flow that
/// stops during the start must find it.
#[tokio::test]
async fn the_runs_are_read_while_a_run_waits_for_the_turn_of_its_agent() {
    let place = Place::new();
    // The writer keeps its conversation: `read` goes to the process that reported `write`, once its turn is over.
    let workflow = WORKFLOW.replace(
        r#"effort = "high" }"#,
        r#"effort = "high", stateless = false }"#,
    );

    fs::write(place.path("workflows/small/workflow.toml"), workflow).expect("it writes");

    let flow = place.serve().await;
    let ui = flow.ui(&flow.token);
    let new = place.new_run(12);

    ui.runs().start(new).await.expect("it is taken");
    wait_for(&flow, "flow-12", "Write", "working").await;

    // The answer comes once the run has the report, which it holds until it has sent `read`.
    let done = place.report("write", "done", json!([]));
    let writer = Caller::Agent(Some(("flow-12", "1-write")));

    flow.call(writer, "task_report", done)
        .await
        .expect("it is taken");

    // Only so that a read that waits for the run fails, rather than hangs.
    let unheld = Duration::from_secs(5);
    // The run is at Read once it has written the hold of the start, which it holds until it has sent `read`.
    let shown = loop {
        let shown = tokio::time::timeout(unheld, ui.runs().show("flow-12".to_owned())).await;
        let shown = shown
            .expect("it does not wait for the run")
            .expect("the run");

        if shown.run.state == "Read" {
            break shown;
        }
    };
    let listed = tokio::time::timeout(unheld, ui.runs().list()).await;
    let calls = || fs::read_to_string(place.path("worktree/calls")).expect("the calls of orca");

    assert_eq!(
        listed
            .expect("it does not wait for the run")
            .expect("the runs"),
        std::slice::from_ref(&shown.run)
    );
    assert_eq!(
        shown.last_report.expect("the report").task,
        "write",
        "it is read as it is now"
    );
    assert_eq!(shown.run.status, Status::Working, "the start is no pause");
    assert!(!calls().contains("--text=Read."), "the run still waits");

    // The changes are read without the run too. A 409, not a 404: the run is in the list.
    let changes = tokio::time::timeout(unheld, ui.runs().changes("flow-12".to_owned())).await;
    let refused = changes
        .expect("it does not wait for the run")
        .expect_err("its repository has no main");
    let unknown = ui.runs().changes("flow-13".to_owned()).await;

    assert_eq!(refused.status(), Some(http::StatusCode::CONFLICT));
    assert_eq!(
        unknown.expect_err("no such run").status(),
        Some(http::StatusCode::NOT_FOUND)
    );

    let kept = kept(&place, "flow-12");

    assert_eq!(
        kept["status"]["paused"]["why"],
        "flow stopped while the task started: its agent may be there, unknown to flow"
    );
    assert_eq!(kept["given"], false);

    let over = json!({
        "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "Done.",
        "background_tasks": [], "session_crons": [],
    });

    assert_eq!(
        flow.turn("flow-12", "1-write", over).await,
        (200, json!({}))
    );

    // The view showed Read and working during the whole start: what ends it is the prompt sent, then the file.
    while !calls().contains("--text=Read.") {
        tokio::task::yield_now().await;
    }

    has_given(&place, "flow-12", "Read").await;
}

/// The same while flow gives the answer of a task asked to the agent that asked, which is still there: the list and
/// the view show the run at work, while its file holds the pause that a flow which stops then must find.
#[tokio::test]
async fn the_runs_are_read_while_an_answer_waits_for_the_turn_of_its_agent() {
    let place = Place::new();
    // The writer asks the sage, and keeps its conversation: the answer goes to the process that asked.
    let workflow = WORKFLOW
        .replace(
            r#"writer = { cli = "claude", model = "opus", effort = "high" }"#,
            "writer = { cli = \"claude\", model = \"opus\", effort = \"high\", stateless = false }\n\
             sage = { cli = \"claude\", model = \"opus\", effort = \"high\", stateless = false }",
        )
        .replace(
            r#"write = { prompt = "write.md", agent = "writer" }"#,
            "write = { prompt = \"write.md\", agent = \"writer\", asks = { advise = 1 } }\n\
             advise = { prompt = \"advise.md\", agent = \"sage\" }",
        );

    fs::write(place.path("workflows/small/workflow.toml"), workflow).expect("it writes");
    fs::write(place.path("workflows/small/advise.md"), "Advise.").expect("it writes");

    let flow = place.serve().await;
    let ui = flow.ui(&flow.token);
    let new = place.new_run(12);
    let calls = || fs::read_to_string(place.path("worktree/calls")).expect("the calls of orca");

    ui.runs().start(new).await.expect("it is taken");
    wait_for(&flow, "flow-12", "Write", "working").await;

    let asks =
        json!([{"kind": "question", "text": "Which one?", "options": ["a", "b"], "to": "advise"}]);
    let writer = Caller::Agent(Some(("flow-12", "1-write")));

    flow.call(
        writer,
        "task_report",
        place.report("write", "needs_answer", asks),
    )
    .await
    .expect("it is taken");

    // The sage has the question once its start has ended.
    while !calls().contains("(2-advise)") {
        tokio::task::yield_now().await;
    }

    has_given(&place, "flow-12", "Write").await;

    let sage = Caller::Agent(Some(("flow-12", "2-advise")));

    flow.call(
        sage,
        "task_report",
        place.report("advise", "done", json!([])),
    )
    .await
    .expect("it is taken");

    // The writer's turn that asked is not over: the answer waits for it, with the run held in its file.
    let paused = "flow stopped while it gave the agent of write the answer to its question, which it may have: tell \
                  it to go on, or restart its task";

    while kept(&place, "flow-12")["status"]["paused"]["why"] != paused {
        tokio::task::yield_now().await;
    }

    // The run changes its view once it has written its file: a change of the places, told after it, is read after the
    // change of that write.
    let mut changes = follow(&ui);

    assert!(matches!(changes.next().await, Some(Followed::Connected)));
    ui.runs().set_parallel(Some(1)).await.expect("it is kept");

    while !matches!(changes.next().await, Some(Followed::Item(Change::Parallel))) {}

    // Only so that a read that waits for the run fails, rather than hangs.
    let unheld = Duration::from_secs(5);
    let shown = tokio::time::timeout(unheld, ui.runs().show("flow-12".to_owned())).await;
    let shown = shown
        .expect("it does not wait for the run")
        .expect("the run");
    let listed = tokio::time::timeout(unheld, ui.runs().list()).await;

    assert_eq!(
        listed
            .expect("it does not wait for the run")
            .expect("the runs"),
        std::slice::from_ref(&shown.run)
    );
    assert_eq!(
        (shown.run.state.as_str(), &shown.run.status),
        ("Write", &Status::Working),
        "the answer is no pause"
    );
    assert!(
        !calls().contains("answers your question"),
        "the run still waits"
    );
    assert_eq!(kept(&place, "flow-12")["given"], true);

    let over = json!({
        "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "Asked.",
        "background_tasks": [], "session_crons": [],
    });

    assert_eq!(
        flow.turn("flow-12", "1-write", over).await,
        (200, json!({}))
    );

    while !calls().contains("--text=The task `advise` answers your question") {
        tokio::task::yield_now().await;
    }

    has_given(&place, "flow-12", "Write").await;
}

/// An agent reads its own run with no `run`, and with one another run, under way, ended, then cleaned. It still
/// reports to its own run alone.
#[tokio::test]
async fn an_agent_reads_the_journal_of_another_run() {
    let place = Place::new();
    let settings = fs::read_to_string(place.path("flow.toml")).expect("the settings");

    fs::write(
        place.path("flow.toml"),
        settings.replace("parallel  = 1", "parallel  = 3"),
    )
    .expect("it writes");

    for worktree in ["other", "third"] {
        fs::create_dir(place.path(worktree)).expect("a folder");
        place.repository(worktree);
    }

    let flow = place.serve().await;

    for (subject, worktree) in [("#12", "worktree"), ("#13", "other"), ("#14", "third")] {
        let new = json!({"body": {
            "workflow": "small", "repo": "4thlabs/flow", "subject": subject, "brief": subject,
            "worktree": place.path(worktree),
        }});

        flow.call(Caller::Maintainer, "runs_start", new)
            .await
            .expect("it is taken");
    }

    for name in ["flow-12", "flow-13", "flow-14"] {
        wait_for(&flow, name, "Write", "working").await;
    }

    let finding = |text: &str| json!([{"kind": "finding", "text": text}]);
    let agent = Caller::Agent(Some(("flow-12", "1-write")));

    // flow-13 is under way, at its second task, and flow-14 comes to its end.
    for (name, worktree, conversation, task, then) in [
        ("flow-13", "other", "1-write", "write", ("Read", "working")),
        ("flow-14", "third", "1-write", "write", ("Read", "working")),
        ("flow-14", "third", "2-read", "read", ("End", "ended")),
    ] {
        let points = finding(&format!("{task} of {name}"));
        let done = place.report_in(worktree, task, "done", points);

        flow.call(
            Caller::Agent(Some((name, conversation))),
            "task_report",
            done,
        )
        .await
        .expect("it is taken");
        wait_for(&flow, name, then.0, then.1).await;
    }

    // Its own run, with no `run`: none of the others.
    assert_eq!(
        flow.call(agent, "task_journal", json!({"to": 99})).await,
        Ok(json!({}))
    );

    // Another run under way, by its index and by its entries, with its points too.
    let under_way = written(&place, "flow-13");
    let index = flow
        .call(agent, "task_journal", json!({"run": "flow-13"}))
        .await
        .expect("its index");

    assert_eq!(index["index"][0]["n"], 1);
    assert_eq!(index["index"][0]["task"], "write");
    assert_eq!(
        flow.call(agent, "task_journal", json!({"run": "flow-13", "to": 99}))
            .await,
        Ok(json!({"entries": under_way}))
    );
    assert_eq!(
        flow.call(
            agent,
            "task_journal",
            json!({"run": "flow-13", "points": ["finding"]})
        )
        .await,
        Ok(json!({"entries": under_way}))
    );

    // One that ended, then the same once cleaned, by the name of its folder in `cleaned/`.
    let ended = written(&place, "flow-14");
    let read_ended = json!({"run": "flow-14", "to": 99});

    assert_eq!(ended.len(), 2);
    assert_eq!(
        flow.call(agent, "task_journal", read_ended.clone()).await,
        Ok(json!({"entries": ended}))
    );

    let cleaned = flow
        .call(Caller::Maintainer, "runs_clean", json!({"run": "flow-14"}))
        .await
        .expect("it is cleaned");

    assert!(
        cleaned
            .as_str()
            .is_some_and(|folder| folder.ends_with("cleaned/flow-14")),
        "{cleaned}"
    );
    assert_eq!(written(&place, "cleaned/flow-14"), ended);
    assert_eq!(
        flow.call(agent, "task_journal", read_ended).await,
        Ok(json!({"entries": ended}))
    );

    // A name that no run has is refused, and named.
    let error = flow
        .call(agent, "task_journal", json!({"run": "flow-99"}))
        .await
        .expect_err("no such run");

    assert!(error.contains(r#"flow has no run \"flow-99\""#), "{error}");

    // The agent that read the others reports to its own run alone.
    let done = place.report("write", "done", finding("write of flow-12"));

    flow.call(agent, "task_report", done)
        .await
        .expect("it is taken");

    let own = written(&place, "flow-12");

    assert_eq!(own.len(), 1);
    assert_eq!(
        own[0]["report"]["points"][0]["text"], "write of flow-12",
        "{own:?}"
    );
    assert_eq!(written(&place, "flow-13"), under_way);
    assert_eq!(
        flow.call(agent, "task_journal", json!({"to": 99})).await,
        Ok(json!({"entries": own}))
    );
}

/// A workflow whose prompt names the earlier runs of its subject.
const EARLIER: &str = r#"
description = "Writes once."
first = "Write"

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer" }

[state.Write]
do = "write"
next = [{ id = "W", to = "End" }]

[state.End]
"#;

/// Starts a run of `EARLIER` on `repo` and `subject`, in the new worktree `worktree`, and takes it to its end: its
/// name, and the prompt of its task.
async fn through(
    flow: &Flow,
    place: &Place,
    repo: &str,
    subject: &str,
    worktree: &str,
) -> (String, String) {
    fs::create_dir(place.path(worktree)).expect("a folder");
    place.repository(worktree);

    let new = json!({"body": {
        "workflow": "earlier", "repo": repo, "subject": subject, "brief": subject,
        "worktree": place.path(worktree),
    }});
    let started = flow
        .call(Caller::Maintainer, "runs_start", new)
        .await
        .expect("it is taken");
    let name = started["name"].as_str().expect("its name").to_owned();

    wait_for(flow, &name, "Write", "working").await;

    let prompt = fs::read_to_string(place.path(&format!("runs/{name}/prompts/1-write.md")));
    let done = place.report_in(worktree, "write", "done", json!([]));

    flow.call(Caller::Agent(Some((&name, "1-write"))), "task_report", done)
        .await
        .expect("it is taken");
    wait_for(flow, &name, "End", "ended").await;

    (name, prompt.expect("the prompt"))
}

/// A run gives its prompts the names of the earlier runs of its repository and subject, oldest first, a cleaned one by
/// its folder in `cleaned/`, which `task_journal` reads.
#[tokio::test]
async fn a_run_names_the_earlier_runs_of_its_subject() {
    let place = Place::new();

    fs::create_dir(place.path("workflows/earlier")).expect("a folder");
    fs::write(place.path("workflows/earlier/workflow.toml"), EARLIER).expect("it writes");
    fs::write(
        place.path("workflows/earlier/write.md"),
        "Earlier: {{run.earlier}}",
    )
    .expect("it writes");

    let flow = place.serve().await;
    let (first, prompt) = through(&flow, &place, "4thlabs/flow", "#12", "w1").await;

    assert_eq!(
        (first.as_str(), prompt.as_str()),
        ("flow-12", "Earlier: []")
    );

    let (second, prompt) = through(&flow, &place, "4thlabs/flow", "#12", "w2").await;

    assert_eq!(
        (second.as_str(), prompt.as_str()),
        ("flow-12-2", r#"Earlier: ["flow-12"]"#)
    );

    let cleaned = flow
        .call(Caller::Maintainer, "runs_clean", json!({"run": "flow-12"}))
        .await
        .expect("it is cleaned");

    assert!(
        cleaned
            .as_str()
            .is_some_and(|folder| folder.ends_with("cleaned/flow-12")),
        "{cleaned}"
    );

    // The third is told of both, the cleaned one too, and reads its journal by that name.
    let (third, prompt) = through(&flow, &place, "4thlabs/flow", "#12", "w3").await;

    assert_eq!(
        (third.as_str(), prompt.as_str()),
        ("flow-12-3", r#"Earlier: ["flow-12","flow-12-2"]"#)
    );

    let agent = Caller::Agent(Some(("flow-12-3", "1-write")));
    let read = json!({"run": "flow-12", "to": 99});

    assert_eq!(
        flow.call(agent, "task_journal", read).await,
        Ok(json!({"entries": written(&place, "cleaned/flow-12")}))
    );

    // Another subject, or the same subject of another repository, has no earlier run.
    for (repo, subject, worktree) in [
        ("4thlabs/flow", "#13", "w4"),
        ("4thlabs/other", "#12", "w5"),
    ] {
        let (_, prompt) = through(&flow, &place, repo, subject, worktree).await;

        assert_eq!(prompt, "Earlier: []", "{repo} {subject}");
    }
}

/// A workflow whose task has a name that is not ASCII, as a header cannot hold it.
const ACCENTS: &str = r#"
description = "Revises."
first = "Revise"

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
"révision" = { prompt = "revise.md", agent = "writer" }

[state.Revise]
do = "révision"
next = [{ id = "R", to = "End" }]

[state.End]
"#;

#[tokio::test]
async fn a_task_whose_name_is_not_ascii_reports() {
    let place = Place::new();

    fs::create_dir(place.path("workflows/accents")).expect("a folder");
    fs::write(place.path("workflows/accents/workflow.toml"), ACCENTS).expect("it writes");
    fs::write(place.path("workflows/accents/revise.md"), "Revise.").expect("it writes");

    let flow = place.serve().await;
    let new = json!({"body": {
        "workflow": "accents", "repo": "4thlabs/flow", "subject": "#12", "brief": "#12", "worktree": place.path("worktree"),
    }});

    flow.call(Caller::Maintainer, "runs_start", new)
        .await
        .expect("it is taken");

    while flow.show().await["run"]["status"] == "queued" {}

    // Its settings say its conversation, `1-révision`, in the characters of a header.
    let calls = fs::read_to_string(place.path("worktree/calls")).expect("the calls of orca");

    assert!(
        calls.contains(r#""X-Flow-Conversation":"1-r%C3%A9vision""#),
        "{calls}"
    );

    let agent = Caller::Agent(Some(("flow-12", "1-r%C3%A9vision")));
    let done = place.report("révision", "done", json!([]));

    flow.call(agent, "task_report", done)
        .await
        .expect("it is taken");

    while flow.show().await["run"]["status"] == "working" {}

    assert_eq!(flow.show().await["run"]["state"], "End");
}

#[tokio::test]
async fn a_page_of_a_browser_is_refused() {
    let place = Place::new();
    let flow = place.serve().await;
    let request = reqwest::Client::new()
        .post(format!("{}/mcp", flow.url))
        .header("origin", "https://example.com")
        .header("content-type", "application/json")
        .body("{}");
    let answer = request.send().await.expect("it answers");

    assert_eq!(answer.status(), 403);

    let hook = reqwest::Client::new()
        .post(format!("{}/hooks/turns/1-write", flow.url))
        .header("origin", "https://example.com");

    assert_eq!(hook.send().await.expect("it answers").status(), 403);

    // The page reads routes that ask for no token, and that only read.
    let document = serde_json::to_value(Page::openapi()).expect("it is JSON");

    for (path, methods) in document["paths"].as_object().expect("the paths") {
        let methods: Vec<_> = methods.as_object().expect("its methods").keys().collect();

        assert_eq!(methods, ["get"], "{path}");
    }

    // The routes of the agents are tools only: they take no token.
    let document = serde_json::to_value(Agents::openapi()).expect("it is JSON");
    let paths = document["paths"].as_object().expect("the paths").keys();

    for path in paths.chain(&["/api/report".to_owned(), "/api/journal".to_owned()]) {
        for request in [
            reqwest::Client::new().get(format!("{}{path}", flow.url)),
            reqwest::Client::new().post(format!("{}{path}", flow.url)),
        ] {
            let answer = request.send().await.expect("it answers");

            assert_eq!(answer.status(), 404, "{path}");
        }
    }
}

#[tokio::test]
async fn the_page_reads_a_workflow() {
    let place = Place::new();

    fs::create_dir(place.path("page")).expect("a folder");
    fs::write(place.path("page/index.html"), "<p>flow</p>").expect("it writes");

    let settings = fs::read_to_string(place.path("flow.toml")).expect("the settings");

    fs::write(
        place.path("flow.toml"),
        format!("{settings}page = 'page'\n"),
    )
    .expect("it writes");
    fs::create_dir(place.path("workflows/wrong")).expect("a folder");
    fs::write(place.path("workflows/wrong/workflow.toml"), "first = 'A'").expect("it writes");

    let flow = place.serve().await;
    let get = async |path: &str| {
        let answer = reqwest::Client::new()
            .get(format!("{}{path}", flow.url))
            .header("accept", "text/html")
            .send()
            .await
            .expect("it answers");
        let status = answer.status().as_u16();

        (status, answer.text().await.expect("it ends"))
    };

    let (status, small) = get("/api/workflows/small").await;
    let small: Value = serde_json::from_str(&small).expect("JSON");

    assert_eq!(status, 200);
    assert_eq!(
        small,
        json!({
            "name": "small", "description": "Writes, then reads.", "first": "Write", "lets": [],
            "states": [
                {"name": "End", "next": []},
                {"name": "Read", "task": "read", "agent": "writer", "next": [{"id": "R", "to": "End"}]},
                {"name": "Write", "task": "write", "agent": "writer", "next": [{"id": "W", "to": "Read"}]},
            ],
            "tasks": [
                {"name": "read", "agent": "writer", "asks": []},
                {"name": "write", "agent": "writer", "asks": []},
            ],
            "agents": [
                {"name": "writer", "cli": "claude", "model": "opus", "effort": "high", "stateless": true},
            ],
            "points": [
                {"name": "finding", "about": "Something to fix.", "keys": [
                    {"name": "id", "about": "Its name.", "required": true, "form": "id"},
                    {"name": "text", "about": "What is wrong.", "required": true, "form": "text"},
                ]},
            ],
        })
    );

    let (status, error) = get("/api/workflows/wrong").await;

    assert_eq!(status, 422);
    assert!(error.contains("missing field"), "{error}");

    for path in [
        "/api/workflows/none",
        "/api/workflows/..%2Fworkflows%2Fsmall",
    ] {
        assert_eq!(get(path).await.0, 404, "{path}");
    }

    // A site whose name leads to this machine is refused: its page would read the answer.
    let rebound = reqwest::Client::new()
        .get(format!("{}/api/workflows", flow.url))
        .header("host", "evil.example")
        .send()
        .await
        .expect("it answers");

    assert_eq!(rebound.status(), 403);

    // The page has the paths of its router.
    for path in ["/", "/workflows/small"] {
        assert_eq!(get(path).await, (200, "<p>flow</p>".to_owned()), "{path}");
    }
}

/// Every file of `folder` and of its folders, by its path, with its bytes.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();

    for entry in fs::read_dir(folder).expect("the folder") {
        let path = entry.expect("an entry").path();

        match path.is_dir() {
            true => found.extend(files(&path)),
            false => {
                let bytes = fs::read(&path).expect("the file");

                found.insert(path, bytes);
            }
        }
    }

    found
}

/// A second flow on the same runs stops with its reason before it opens a run, even before it listens: it changes no
/// file of the runs.
#[tokio::test]
async fn a_second_flow_on_the_same_runs_stops_before_it_opens_them() {
    let place = Place::new();
    let flow = place.serve().await;
    let ui = flow.ui(&flow.token);
    let new = place.new_run(12);

    // No run leaves the queue: the first flow writes nothing more meanwhile.
    ui.runs().set_parallel(Some(0)).await.expect("it is kept");
    ui.runs().start(new).await.expect("it is taken");

    let runs = place.path("runs");
    let before = files(&runs);
    let second = tokio::process::Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("serve")
        .arg(place.path("flow.toml"))
        .kill_on_drop(true)
        .output();
    // Only so that a second flow that serves fails, rather than hangs.
    let output = tokio::time::timeout(Duration::from_secs(30), second).await;
    let output = output.expect("it stops").expect("it runs");
    let printed = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{printed}");
    assert!(
        printed.contains(&format!(
            "another flow has the runs of {}: stop it first",
            runs.display()
        )),
        "{printed}"
    );
    assert!(before.contains_key(&runs.join("flow-12/run.json")));
    assert_eq!(files(&runs), before);
}

/// A flow built without its window says how to build it, before it touches anything: it opens no run.
// Built with its window, `flow window` opens it.
#[cfg(not(feature = "window"))]
#[test]
fn a_flow_without_its_window_says_how_to_build_it() {
    let place = Place::new();
    let output = Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("window")
        .arg(place.path("flow.toml"))
        .output()
        .expect("it runs");
    let printed = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{printed}");
    // How to build it.
    assert!(
        printed.contains("built without its window") && printed.contains("--features window"),
        "{printed}"
    );
    assert!(!place.path("runs").exists());
}

#[test]
fn wrong_settings_are_refused() {
    let place = Place::new();
    let file = place.path("flow.toml");
    let right = fs::read_to_string(&file).expect("the settings");
    let hash = right.lines().next().expect("the line of the hash");

    let without_hash = right.replace(&format!("{hash}\n"), "");
    let theme = place.path("theme.toml");

    fs::write(&theme, "attention = \"red\"\nshade = \"#000000\"\n").expect("it writes");

    let wrong_colour = format!("`theme`, {}:1: attention: ", theme.display());
    let unknown_name = format!("`theme`, {}:2: shade: ", theme.display());
    let no_theme = format!("`theme`, {}: ", place.path("nowhere.toml").display());
    let ui = "\n[ui]\nlisten = '127.0.0.1:0'\n";
    let hosts =
        "hosts = ['https://flow.example.com', 'flow.example.com:443', 'flow.example.com']\n";

    for (settings, expected) in [
        (
            right.replace("127.0.0.1:0", "0.0.0.0:0"),
            vec!["other machines could reach flow"],
        ),
        (
            right.replace(hash, "token_hash = 'abc'"),
            vec![
                "`token_hash` is the SHA-256 of the token, in 64 hex digits: `flow token` gives one",
            ],
        ),
        (
            right.replace("language", "langage"),
            vec!["unknown field `langage`"],
        ),
        (
            right.replace("parallel  = 1", "parallel  = 1\npage = 'nowhere'"),
            vec!["`page` has no"],
        ),
        (
            format!("{without_hash}{ui}"),
            vec!["`[ui]` needs `token_hash`"],
        ),
        (
            format!("{right}{ui}").replace("127.0.0.1:0", "127.0.0.1:4999"),
            vec!["`ui.listen` is the `listen` of flow"],
        ),
        // Each origin that is not one is told.
        (
            format!(
                "{right}origins = ['*', 'http://127.0.0.1:8790/app', 'https://*.example.com', 'http://127.0.0.1:8790', \
                 'HTTP://LocalHost:8790', 'http://localhost:80', 'https://[0:0::1]:8790']\n"
            ),
            vec![
                "`origins`: `*` is not an origin",
                "`origins`: `http://127.0.0.1:8790/app` is not an origin",
                "`origins` takes origins, with no pattern: `https://*.example.com` is one",
                "`origins`: a browser writes `HTTP://LocalHost:8790` as `http://localhost:8790`: write it so",
                "`origins`: a browser writes `http://localhost:80` as `http://localhost`: write it so",
                "`origins`: a browser writes `https://[0:0::1]:8790` as `https://[::1]:8790`: write it so",
            ],
        ),
        // A forge takes the name of a variable, and nothing else.
        (
            format!("{right}[forges.'github.com']\ntoken_env = 'X'\nkind = 'github'\n"),
            vec!["unknown field `kind`"],
        ),
        (
            format!("{right}[forges.'github.com']\n"),
            vec!["missing field `token_env`"],
        ),
        // Each problem of a theme is told, with its line.
        (
            format!("{right}theme = 'theme.toml'\n"),
            vec![wrong_colour.as_str(), unknown_name.as_str()],
        ),
        (
            format!("{right}theme = 'nowhere.toml'\n"),
            vec![no_theme.as_str()],
        ),
        // Each problem is told.
        (
            format!("{right}{ui}{hosts}"),
            vec![
                "`ui.hosts` takes names of host alone, with no scheme, port or path: \"https://flow.example.com\"",
                "\"flow.example.com:443\" is not one",
            ],
        ),
    ] {
        fs::write(&file, &settings).expect("it writes");

        let mut program = Command::new(env!("CARGO_BIN_EXE_flow"));
        let output = program.arg("serve").arg(&file).output().expect("it runs");
        let error = String::from_utf8(output.stderr).expect("UTF-8");

        assert!(!output.status.success(), "{settings}");

        for expected in expected {
            assert!(error.contains(expected), "{error}");
        }

        assert!(!error.contains("\"flow.example.com\" is not"), "{error}");
        assert!(!error.contains("`http://127.0.0.1:8790` is"), "{error}");
    }

    // Refused before flow opens its runs.
    assert!(!place.path("runs").exists());
}

/// flow needs the token of a forge only once a run is at a task that it does itself: it starts without it, and says then
/// what it lacks.
#[tokio::test]
async fn the_token_of_a_forge_is_read_at_the_task_that_needs_it() {
    const WORKFLOW: &str = r#"
description = "Publishes."
first = "Publish"

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
publish = { forge = "publish.md" }

[state.Publish]
do = "publish"
next = [{ id = "P", to = "End" }]

[state.End]
"#;

    let place = Place::new();
    let settings = Settings::read(&place.path("flow.toml")).expect("they are right");

    assert!(settings.forges.is_empty());

    // The remote is at GitHub, and the program that git calls to reach it answers from a folder of the test.
    let ssh = place.path("ssh.sh");
    let script = format!("cd '{}' && eval \"$2\"\n", place.folder.path().display());

    fs::write(&ssh, script).expect("it writes");
    place.git_in(".", &["clone", "--quiet", "--bare", "worktree", "o/r.git"]);
    place.git_in("o/r.git", &["branch", "main"]);
    place.git_in("o/r.git", &["symbolic-ref", "HEAD", "refs/heads/main"]);

    for args in [
        &["remote", "add", "origin", "git@github.com:o/r.git"][..],
        &["config", "ssh.variant", "simple"],
        &[
            "config",
            "core.sshCommand",
            &format!("sh '{}'", ssh.display()),
        ],
    ] {
        place.git_in("worktree", args);
    }

    fs::write(place.path("workflows/small/workflow.toml"), WORKFLOW).expect("it writes");
    fs::write(place.path("workflows/small/publish.md"), "A title\n").expect("it writes");
    place.add_settings(
        "\n[forges.'github.com']\ntoken_env = 'FLOW_TEST_NOT_SET'\n[forges.'example.com']\ntoken_env = 'X'\n",
    );

    let flow = place.serve().await;
    let new = json!({"body": place.new_run(12)});

    flow.call(Caller::Maintainer, "runs_start", new)
        .await
        .expect("it is queued");

    let why = loop {
        let run = json!({"run": "flow-12"});
        let shown = flow.call(Caller::Maintainer, "runs_show", run).await;
        let status = &shown.expect("the run")["run"]["status"];

        if let Some(why) = status["paused"]["why"].as_str() {
            break why.to_owned();
        }
    };

    assert!(
        why.contains("the environment variable `FLOW_TEST_NOT_SET` is not set"),
        "{why}"
    );
}

/// A page of an origin that the settings name calls the routes of the UI, behind the token, with the headers of CORS,
/// and its preflight is answered. A page of any other origin is still refused, and the tools refuse the one named too.
#[tokio::test]
async fn the_settings_name_the_pages_of_other_origins() {
    let place = Place::new();

    place.add_settings("origins = ['http://127.0.0.1:8790']\n");

    let flow = place.serve().await;
    let (page, other) = ("http://127.0.0.1:8790", "http://127.0.0.1:8791");
    let bearer = format!("Bearer {}", flow.token);
    let client = reqwest::Client::new();
    let runs = format!("{}/api/runs", flow.url);
    let allowed = |answer: &reqwest::Response| {
        let header = answer.headers().get("access-control-allow-origin");

        header
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let call = async |origin: &str| {
        let request = client
            .get(&runs)
            .header("origin", origin)
            .header("sec-fetch-site", "same-site")
            .header("authorization", &bearer);

        request.send().await.expect("it answers")
    };

    let answer = call(page).await;

    assert_eq!(answer.status(), 200);
    assert_eq!(allowed(&answer).as_deref(), Some(page));

    let preflight = client
        .request(reqwest::Method::OPTIONS, &runs)
        .header("origin", page)
        .header("access-control-request-method", "GET")
        .header("access-control-request-headers", "authorization")
        .send()
        .await
        .expect("it answers");

    assert!(preflight.status().is_success(), "{}", preflight.status());
    assert_eq!(allowed(&preflight).as_deref(), Some(page));

    let answer = call(other).await;

    assert_eq!(answer.status(), 403);
    assert_eq!(allowed(&answer), None);

    // No token, no runs: the page of the origin named takes the token too.
    let (status, _) = get(&flow.url, "/api/runs", &[("origin", page)]).await;

    assert_eq!(status, 401);

    let hello = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}});

    for path in ["/mcp", "/agent/mcp"] {
        let answer = client
            .post(format!("{}{path}", flow.url))
            .header("origin", page)
            .header("authorization", &bearer)
            .header("accept", "application/json, text/event-stream")
            .header("content-type", "application/json")
            .body(hello.to_string())
            .send()
            .await
            .expect("it answers");

        assert_eq!(answer.status(), 403, "{path}");
    }
}

/// The UI reads the theme of the settings behind the token: the colour of each name that it gives, and flow's for the
/// others.
#[tokio::test]
async fn the_ui_reads_the_theme_of_the_settings() {
    let place = Place::new();

    fs::write(place.path("theme.toml"), "attention = \"#FF0000\"\n").expect("it writes");
    place.add_settings("theme = 'theme.toml'\n");

    let flow = place.serve().await;
    let theme = flow.ui(&flow.token).look().theme().await;
    let expected = Theme {
        attention: "#ff0000".parse().expect("a colour"),
        ..Theme::default()
    };

    assert_eq!(theme.expect("the theme"), expected);

    let refused = flow
        .ui("x")
        .look()
        .theme()
        .await
        .expect_err("another token");

    assert_eq!(refused.status(), Some(http::StatusCode::UNAUTHORIZED));
}

#[test]
fn flow_token_prints_a_token_and_the_line_of_its_hash() {
    let (token, line) = made_token();
    let hash: String = Sha256::digest(token.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    assert_eq!(token.len(), 64);
    assert!(
        token.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{token}"
    );
    assert_eq!(line, format!("token_hash = \"{hash}\""));
    assert_ne!(made_token().0, token);
}

/// What `url` answers to a `GET` of `path`, with `headers`: its status and its text.
async fn get(url: &str, path: &str, headers: &[(&str, &str)]) -> (u16, String) {
    let mut request = reqwest::Client::new().get(format!("{url}{path}"));

    for (name, value) in headers {
        request = request.header(*name, *value);
    }

    let answer = request.send().await.expect("it answers");
    let status = answer.status().as_u16();

    (status, answer.text().await.expect("it ends"))
}

/// What flow tells a caller that sends no token, for a flow at `url` with a hash in its settings or not.
fn send_the_token(url: &str, has_hash: bool) -> String {
    let send = format!(
        "send it as `Authorization: Bearer <token>`, in the MCP settings of this session for the tools of flow, at \
         `{url}/mcp`, with the token that `flow token` printed"
    );

    match has_hash {
        true => format!("this tool takes flow's token: {send}"),
        false => format!(
            "flow has no token yet: run `flow token`, put the line `token_hash = ...` that it prints at the root of \
             flow's settings, restart flow, then {send}"
        ),
    }
}

/// Values of `Authorization` of another scheme than `Bearer`, which carry no token.
const OTHER_SCHEMES: [&str; 2] = ["Basic eDp5", "Bearerx"];

/// What flow tells a caller that sends another token than its own.
const WRONG: &str = "this is not the token whose hash is in flow's settings: send the one that `flow token` printed, \
                     or make a new one with it";

/// The detail of the problem that `text` holds.
fn detail(text: &str) -> String {
    let problem: Value = serde_json::from_str(text).unwrap_or_else(|_| panic!("{text}"));

    problem["detail"]
        .as_str()
        .unwrap_or_else(|| panic!("{text}"))
        .to_owned()
}

/// Each route of `Api` over HTTP, with its group: its operation, its method and its path, for a run `flow-99`.
fn routes(url: &str) -> Vec<(String, reqwest::Method, String)> {
    let document = serde_json::to_value(Api::openapi()).expect("it is JSON");
    let mut routes = Vec::new();

    for (path, methods) in document["paths"].as_object().expect("the paths") {
        for (method, operation) in methods.as_object().expect("its methods") {
            let id = operation["operationId"].as_str().expect("an operation");
            let method = reqwest::Method::from_bytes(method.to_uppercase().as_bytes());
            let path = path
                .replace("{run}", "flow-99")
                .replace("{ticket}", "flow-99")
                .replace("{workflow}", "small");

            routes.push((
                id.to_owned(),
                method.expect("a method"),
                format!("{url}{path}"),
            ));
        }
    }

    routes
}

/// What a route over HTTP answers with `authorization`: its status and its text.
async fn call_route(
    method: &reqwest::Method,
    url: &str,
    authorization: Option<&str>,
) -> (u16, String) {
    let mut request = reqwest::Client::new().request(method.clone(), url);

    if let Some(authorization) = authorization {
        request = request.header("authorization", authorization);
    }

    let answer = request.send().await.expect("it answers");
    let status = answer.status().as_u16();

    // A stream that is answered is not read to its end.
    if status == 200 && method == reqwest::Method::GET && url.ends_with("/events") {
        return (status, String::new());
    }

    (status, answer.text().await.expect("it ends"))
}

/// The arguments of the tool `name` of the user, for a run `flow-99`.
fn arguments(name: &str) -> Value {
    match name {
        "runs_join" => json!({"body": "/nowhere"}),
        "runs_start" => json!({"body": {
            "workflow": "none", "repo": "4thlabs/flow", "subject": "#1", "brief": "#1",
        }}),
        "runs_set_parallel" => json!({"count": 2}),
        "runs_parallel" | "runs_list" | "runs_tickets" => json!({}),
        "runs_add_ticket" => json!({"body": {"run": {
            "workflow": "none", "repo": "4thlabs/flow", "subject": "#1", "brief": "#1",
        }}}),
        "runs_change_ticket" => json!({"ticket": "flow-99", "body": {"to_sort": true}}),
        "runs_say" => json!({"run": "flow-99", "body": "x"}),
        _ => json!({"run": "flow-99"}),
    }
}

#[tokio::test]
async fn each_route_of_the_runs_takes_the_token_over_http_and_mcp() {
    let place = Place::new();
    let flow = place.serve().await;
    let right = format!("Bearer {}", flow.token);
    let mut runs = 0;

    for (id, method, url) in routes(&flow.url) {
        let (none, wrong) = (
            call_route(&method, &url, None).await,
            call_route(&method, &url, Some("Bearer a-wrong-one")).await,
        );
        let (status, _) = call_route(&method, &url, Some(&right)).await;

        assert!(
            ![401, 403].contains(&status),
            "{id} with the token: {status}"
        );
        assert_eq!(wrong.0, 401, "{id} with a wrong token: {}", wrong.1);
        assert_eq!(detail(&wrong.1), WRONG, "{id}");

        // The page reads the workflows with no token.
        if id.starts_with("workflows_") {
            assert!(
                ![401, 403].contains(&none.0),
                "{id} with no token: {}",
                none.1
            );
            continue;
        }

        runs += 1;
        assert_eq!(none.0, 401, "{id} with no token");
        assert_eq!(detail(&none.1), send_the_token(&flow.url, true), "{id}");

        // An `Authorization` of another scheme carries no token, as quoll reads it.
        for other in OTHER_SCHEMES {
            let (status, text) = call_route(&method, &url, Some(other)).await;

            assert_eq!(
                (status, detail(&text)),
                (401, send_the_token(&flow.url, true)),
                "{id} with {other}"
            );
        }
    }

    // The routes of `Runs`, with the four of the conversations, the changes, the theme, and the six of the terminals.
    assert_eq!(runs, 28);

    // With no `[ui]`, flow opens one address only.
    assert_eq!(flow.listening(), 1);
    assert_eq!(flow.remote, None);

    // The same tools, over MCP: the handshake and the list need no token.
    let tools = flow.tools(Caller::Session(None)).await;
    let tools: Vec<&String> = tools
        .iter()
        .filter(|name| name.starts_with("runs_"))
        .collect();

    assert_eq!(tools.len(), 15);

    for name in tools {
        // The error of the tool is the problem of the route, whole.
        let session = async |token| {
            let called = flow
                .call(Caller::Session(token), name, arguments(name))
                .await;

            called.map_err(|problem| detail(&problem))
        };

        assert_eq!(
            session(None).await,
            Err(send_the_token(&flow.url, true)),
            "{name} with no token"
        );
        assert_eq!(
            session(Some("Bearer a-wrong-one")).await,
            Err(WRONG.to_owned()),
            "{name}"
        );

        for other in OTHER_SCHEMES {
            assert_eq!(
                session(Some(other)).await,
                Err(send_the_token(&flow.url, true)),
                "{name} with {other}"
            );
        }

        if let Err(error) = flow.call(Caller::Maintainer, name, arguments(name)).await {
            assert!(!error.contains("token"), "{name}: {error}");
        }
    }

    assert!(
        flow.call(Caller::Session(None), "workflows_list", json!({}))
            .await
            .is_ok()
    );
}

/// What the tool `name` refuses of `arguments`: the status and the detail of its problem.
async fn refusal(flow: &Flow, name: &str, arguments: Value) -> (u64, String) {
    let called = flow.call(Caller::Maintainer, name, arguments).await;
    let problem = called.expect_err("it is refused");
    let status = serde_json::from_str::<Value>(&problem).expect("a problem")["status"].as_u64();

    (status.expect("its status"), detail(&problem))
}

#[tokio::test]
async fn a_ticket_starts_once_the_work_before_it_is_merged() {
    let place = Place::new();

    fs::create_dir(place.path("second")).expect("a folder");
    place.repository("second");

    let mut flow = place.serve().await;
    let call = async |name: &str, arguments: Value| {
        let called = flow.call(Caller::Maintainer, name, arguments).await;

        called.unwrap_or_else(|error| panic!("{name}: {error}"))
    };
    let names = |list: &Value, key: &str| -> Vec<String> {
        let list = list.as_array().expect("a list").iter();

        list.map(|one| one[key].as_str().expect("a name").to_owned())
            .collect()
    };
    let new = |subject: &str, worktree: &str| {
        json!({
            "workflow": "small", "repo": "4thlabs/flow", "subject": subject, "brief": subject,
            "worktree": place.path(worktree),
        })
    };

    // Two tickets, the second after the first. They are to sort, and no run of the list.
    let first = call(
        "runs_add_ticket",
        json!({"body": {"run": new("#1", "worktree")}}),
    )
    .await;
    let second = json!({"body": {"run": new("#2", "second"), "after": ["flow-1"]}});
    let second = call("runs_add_ticket", second).await;

    assert_eq!(
        first,
        json!({
            "name": "flow-1", "run": new("#1", "worktree"), "to_sort": true, "after": [], "waits_for": [],
        })
    );
    assert_eq!(second["waits_for"], json!(["flow-1"]));
    assert_eq!(
        call("runs_tickets", json!({})).await,
        json!([first, second])
    );
    assert_eq!(call("runs_list", json!({})).await, json!([]));
    assert_eq!(
        refusal(&flow, "runs_show", json!({"run": "flow-1"})).await,
        (
            404,
            "\"flow-1\" is a ticket that is not in the queue: `runs_tickets` gives it".to_owned()
        )
    );

    // What is refused changes nothing.
    let mut blank = new("#1", "worktree");

    blank["subject"] = json!(" ");

    let on_first = |change: Value| json!({"ticket": "flow-1", "body": change});

    for (tool, arguments, status, why) in [
        (
            "runs_change_ticket",
            on_first(json!({"after": ["flow-2"]})),
            409,
            "waits for",
        ),
        (
            "runs_change_ticket",
            on_first(json!({"after": ["flow-9"]})),
            409,
            "flow has no run \"flow-9\"",
        ),
        (
            "runs_change_ticket",
            on_first(json!({"place": {"before": "flow-9"}})),
            409,
            "flow-9",
        ),
        (
            "runs_change_ticket",
            on_first(json!({"sorted": true})),
            400,
            "sorted",
        ),
        (
            "runs_change_ticket",
            on_first(json!({"run": blank.clone()})),
            422,
            "the subject is empty",
        ),
        (
            "runs_change_ticket",
            json!({"ticket": "flow-9", "body": {}}),
            404,
            "flow has no run \"flow-9\"",
        ),
        (
            "runs_add_ticket",
            json!({"body": {"run": blank}}),
            422,
            "the subject is empty",
        ),
        (
            "runs_add_ticket",
            json!({"body": {"run": new("#3", "third"), "to_sort": false}}),
            400,
            "to_sort",
        ),
        (
            "runs_merged",
            json!({"run": "flow-1"}),
            409,
            "the run is not started",
        ),
        (
            "runs_merged",
            json!({"run": "flow-9"}),
            404,
            "flow has no run \"flow-9\"",
        ),
    ] {
        let (code, text) = refusal(&flow, tool, arguments).await;

        assert_eq!(code, status, "{tool}: {text}");
        assert!(text.contains(why), "{tool}: {text}");
    }

    assert_eq!(
        call("runs_tickets", json!({})).await,
        json!([first, second])
    );

    // The user lets both start. The second one still waits, out of the list.
    for name in ["flow-2", "flow-1"] {
        let start = json!({"ticket": name, "body": {"to_sort": false}});

        assert_eq!(call("runs_change_ticket", start).await["to_sort"], false);
    }

    wait_for(&flow, "flow-1", "Write", "working").await;

    let (code, why) = refusal(
        &flow,
        "runs_change_ticket",
        on_first(json!({"to_sort": true})),
    )
    .await;

    assert_eq!(code, 409, "{why}");
    assert!(why.contains("started"), "{why}");
    assert_eq!(
        names(&call("runs_list", json!({})).await, "name"),
        ["flow-1"]
    );
    assert_eq!(
        names(&call("runs_tickets", json!({})).await, "name"),
        ["flow-2"]
    );

    // Its end releases nothing, here by a stop: the user says that its work is merged.
    call("runs_stop", json!({"run": "flow-1"})).await;
    assert_eq!(
        call("runs_tickets", json!({})).await[0]["waits_for"],
        json!(["flow-1"])
    );
    assert_eq!(
        refusal(&flow, "runs_show", json!({"run": "flow-2"}))
            .await
            .0,
        404
    );
    assert_eq!(
        call("runs_merged", json!({"run": "flow-1"})).await,
        json!(["flow-2"])
    );
    wait_for(&flow, "flow-2", "Write", "working").await;
    assert_eq!(
        names(&call("runs_list", json!({})).await, "name"),
        ["flow-1", "flow-2"]
    );
    assert_eq!(call("runs_tickets", json!({})).await, json!([]));

    // A clean takes a ticket away.
    let third = json!({"body": {"run": new("#3", "worktree")}});

    assert_eq!(call("runs_add_ticket", third).await["name"], "flow-3");
    call("runs_clean", json!({"run": "flow-3"})).await;
    assert_eq!(call("runs_tickets", json!({})).await, json!([]));

    // One whose workflow is gone once flow starts again says why it does not start.
    let other = place.path("workflows/other");

    fs::create_dir(&other).expect("a folder");

    for file in ["workflow.toml", "write.md", "read.md"] {
        fs::copy(place.path("workflows/small").join(file), other.join(file)).expect("it is copied");
    }

    let mut fourth = new("#4", "worktree");

    fourth["workflow"] = json!("other");

    let fourth = call("runs_add_ticket", json!({"body": {"run": fourth}})).await;

    assert!(fourth.get("problem").is_none(), "{fourth}");
    flow.program.kill().await.expect("it stops");
    fs::remove_dir_all(other).expect("it is there");

    let flow = place.serve().await;
    let tickets = flow
        .call(Caller::Maintainer, "runs_tickets", json!({}))
        .await;

    assert_eq!(
        tickets.expect("the tickets")[0]["problem"],
        "\"other\" names no workflow"
    );
}

#[tokio::test]
async fn with_no_token_in_the_settings_flow_says_how_to_make_one() {
    let place = Place::new();

    place.forget_token();

    let flow = place.serve().await;
    let expected = send_the_token(&flow.url, false);

    for authorization in [None, Some("Bearer x")] {
        let (status, text) = call_route(
            &reqwest::Method::GET,
            &format!("{}/api/runs", flow.url),
            authorization,
        )
        .await;

        assert_eq!(
            (status, detail(&text)),
            (401, expected.clone()),
            "{authorization:?}"
        );
    }

    for token in [None, Some("Bearer x")] {
        let listed = flow
            .call(Caller::Session(token), "runs_list", json!({}))
            .await;

        assert_eq!(
            listed.map_err(|problem| detail(&problem)),
            Err(expected.clone()),
            "{token:?}"
        );
    }
}

#[tokio::test]
async fn the_routes_refuse_another_machine_and_another_site() {
    let place = Place::new();
    let flow = place.serve().await;
    let bearer = format!("Bearer {}", flow.token);
    let host = flow.url.trim_start_matches("http://").to_owned();
    let own = format!("http://{host}");

    for (header, expected) in [
        (None, 200),
        (Some(("sec-fetch-site", "same-origin")), 200),
        (Some(("origin", own.as_str())), 200),
        (Some(("host", "evil.example")), 403),
        (Some(("origin", "https://example.com")), 403),
        (Some(("sec-fetch-site", "cross-site")), 403),
        (Some(("origin", "null")), 403),
    ] {
        let mut headers = vec![("authorization", bearer.as_str())];

        headers.extend(header);
        assert_eq!(
            get(&flow.url, "/api/runs", &headers).await.0,
            expected,
            "{header:?}"
        );
    }
}

/// What the UI knows of the runs: each one, and how many work at once.
#[derive(Debug, Default, PartialEq)]
struct Seen {
    runs: BTreeMap<String, RunDetail>,
    parallel: Option<Parallel>,
}

impl Seen {
    /// Everything, as the UI reads it once it follows the changes.
    async fn read(ui: &ApiClient) -> Self {
        let mut runs = BTreeMap::new();

        for run in ui.runs().list().await.expect("the runs") {
            let detail = ui.runs().show(run.name.clone()).await.expect("the run");

            runs.insert(run.name, detail);
        }

        let parallel = Some(ui.runs().parallel().await.expect("the number"));

        Self { runs, parallel }
    }

    /// Takes the changes of `changes` until `done` holds, reading what each one says changed.
    async fn until(
        &mut self,
        ui: &ApiClient,
        changes: &mut (impl Stream<Item = Followed<Change>> + Unpin),
        done: impl Fn(&Self) -> bool,
    ) {
        loop {
            match changes.next().await.expect("it follows") {
                Followed::Connected => *self = Self::read(ui).await,
                Followed::Item(Change::Run { name }) => match ui.runs().show(name.clone()).await {
                    Ok(detail) => {
                        self.runs.insert(name, detail);
                    }
                    Err(error) if error.status() == Some(http::StatusCode::NOT_FOUND) => {
                        self.runs.remove(&name);
                    }
                    Err(error) => panic!("{error}"),
                },
                Followed::Item(Change::Parallel) => {
                    self.parallel = Some(ui.runs().parallel().await.expect("the number"));
                }
                other => panic!("{other:?}"),
            }

            if done(self) {
                return;
            }
        }
    }

    /// The state and the status of the run `name`.
    fn of(&self, name: &str) -> Option<(&str, &Status)> {
        let run = &self.runs.get(name)?.run;

        Some((run.state.as_str(), &run.status))
    }
}

/// The changes, as the UI follows them.
fn follow(ui: &ApiClient) -> impl Stream<Item = Followed<Change>> + Unpin {
    let ui = ui.clone();

    Box::pin(client::follow(async move || ui.runs().events().await))
}

#[tokio::test]
async fn the_ui_follows_a_run_and_finds_it_again_after_a_cut() {
    let place = Place::new();
    let flow = place.serve().await;
    let ui = flow.ui(&flow.token);
    let mut seen = Seen::default();
    let mut changes = follow(&ui);
    let writer = Caller::Agent(Some(("flow-12", "1-write")));

    seen.until(&ui, &mut changes, |_| true).await;
    assert!(seen.runs.is_empty());

    let new = place.new_run(12);

    assert_eq!(
        ui.runs().start(new).await.expect("it is taken").status,
        Status::Queued
    );
    seen.until(&ui, &mut changes, |seen| {
        seen.of("flow-12") == Some(("Write", &Status::Working))
    })
    .await;

    let question = json!([{"kind": "question", "text": "Which one?", "options": ["a", "b"]}]);

    flow.call(
        writer,
        "task_report",
        place.report("write", "needs_decision", question),
    )
    .await
    .expect("it is taken");
    seen.until(&ui, &mut changes, |seen| {
        seen.of("flow-12") == Some(("Write", &Status::Asking))
    })
    .await;

    // The stream is cut, and the run goes on meanwhile.
    drop(changes);
    ui.runs()
        .say("flow-12".to_owned(), "a".to_owned())
        .await
        .expect("it is said");
    ui.runs().set_parallel(Some(3)).await.expect("it is kept");

    let mut changes = follow(&ui);

    seen.until(&ui, &mut changes, |_| true).await;
    assert_eq!(seen.of("flow-12"), Some(("Write", &Status::Working)));
    assert_eq!(seen.parallel.map(|parallel| parallel.count), Some(3));
    assert_eq!(seen, Seen::read(&ui).await);

    for (agent, task, next) in [
        (writer, "write", ("Read", Status::Working)),
        (
            Caller::Agent(Some(("flow-12", "4-read"))),
            "read",
            ("End", Status::Ended),
        ),
    ] {
        flow.call(agent, "task_report", place.report(task, "done", json!([])))
            .await
            .expect("it is taken");
        seen.until(&ui, &mut changes, |seen| {
            seen.of("flow-12") == Some((next.0, &next.1))
        })
        .await;
    }

    assert_eq!(seen, Seen::read(&ui).await);

    ui.runs()
        .clean("flow-12".to_owned())
        .await
        .expect("it is cleaned");
    seen.until(&ui, &mut changes, |seen| seen.runs.is_empty())
        .await;
    assert_eq!(seen, Seen::read(&ui).await);
}

/// The settings of a second address, at the end of the settings of a place.
const UI: &str = "\n[ui]\nlisten = '127.0.0.1:0'\nhosts = ['Flow.Example.com']\n";

#[tokio::test]
async fn the_second_address_serves_the_routes_of_the_ui_alone_behind_the_token() {
    let place = Place::new();

    place.add_settings(UI);

    let flow = place.serve().await;
    let remote = flow.remote.clone().expect("a second address");
    let bearer = format!("Bearer {}", flow.token);
    let authorized = [("authorization", bearer.as_str())];

    assert_eq!(flow.listening(), 2);

    // What takes no token is never there.
    for path in ["/mcp", "/agent/mcp", "/hooks/turns/1-write"] {
        let answer = reqwest::Client::new()
            .post(format!("{remote}{path}"))
            .header("content-type", "application/json")
            .body("{}")
            .send()
            .await
            .expect("it answers");

        assert_eq!(answer.status(), 404, "{path}");
    }

    // No route answers without the token there, not even the workflows: an `Authorization` of another scheme is none.
    for path in ["/api/runs", "/api/workflows"] {
        for authorization in [None, Some(OTHER_SCHEMES[0]), Some(OTHER_SCHEMES[1])] {
            let headers: Vec<_> = authorization
                .map(|value| ("authorization", value))
                .into_iter()
                .collect();
            let (status, text) = get(&remote, path, &headers).await;

            assert_eq!(status, 401, "{path} with {authorization:?}");
            assert_eq!(
                detail(&text),
                "this route takes flow's token: send it as `Authorization: Bearer <token>`, with the token that `flow \
                 token` printed",
                "{path} with {authorization:?}"
            );
        }

        let (status, text) = get(&remote, path, &[("authorization", "Bearer a-wrong-one")]).await;

        assert_eq!((status, detail(&text)), (401, WRONG.to_owned()), "{path}");
        assert_eq!(get(&remote, path, &authorized).await.0, 200, "{path}");
    }

    // A name of `hosts`, with its port or not, but on the second address only.
    for (url, host, expected) in [
        (&remote, "flow.example.com", 200),
        (&remote, "FLOW.example.com:443", 200),
        (&remote, "evil.example", 403),
        (&flow.url, "flow.example.com", 403),
    ] {
        let headers = [authorized[0], ("host", host)];

        assert_eq!(
            get(url, "/api/runs", &headers).await.0,
            expected,
            "{url} {host}"
        );
    }

    // A page of another site, as on `listen`.
    let headers = [
        authorized[0],
        ("host", "flow.example.com"),
        ("origin", "https://evil.example"),
    ];

    assert_eq!(get(&remote, "/api/runs", &headers).await.0, 403);
}

#[tokio::test]
async fn a_flow_with_a_second_address_stops_on_sigterm() {
    let place = Place::new();

    place.add_settings(UI);

    let mut flow = place.serve().await;
    let remote = flow.remote.clone().expect("a second address");
    let pid = flow.program.id().expect("it runs");

    // A stream stays open on the second address while flow stops.
    let events = reqwest::Client::new()
        .get(format!("{remote}/api/events"))
        .header("authorization", format!("Bearer {}", flow.token))
        .send()
        .await
        .expect("it answers");

    assert_eq!(events.status(), 200);

    let killed = Command::new("kill")
        .arg("-TERM")
        .arg(pid.to_string())
        .status();

    assert!(killed.expect("kill runs").success());

    let stopped = flow.program.wait().await.expect("it stops");

    assert!(stopped.success(), "{stopped:?}");
    drop(events);
}

#[tokio::test]
async fn an_address_that_flow_cannot_take_is_named() {
    let place = Place::new();
    let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("an address");
    let address = taken.local_addr().expect("its address").to_string();
    let file = place.path("flow.toml");
    let right = fs::read_to_string(&file).expect("the settings");

    for (settings, expected) in [
        (
            right.replace("127.0.0.1:0", &address),
            format!("flow cannot listen on `listen`, {address}"),
        ),
        (
            format!("{right}\n[ui]\nlisten = '{address}'\n"),
            format!("flow cannot listen on `ui.listen`, {address}"),
        ),
    ] {
        fs::write(&file, &settings).expect("it writes");

        let output = Command::new(env!("CARGO_BIN_EXE_flow"))
            .arg("serve")
            .arg(&file)
            .output();
        let output = output.expect("it runs");
        let error = String::from_utf8(output.stderr).expect("UTF-8");

        assert!(!output.status.success(), "{settings}");
        assert!(error.contains(&expected), "{error}");
    }

    drop(taken);
}

/// The folder where Claude Code keeps the conversations of an agent in `worktree`, in the folder of Claude of the place.
fn claude_folder(place: &Place, worktree: &Path) -> PathBuf {
    let name: String = worktree
        .to_string_lossy()
        .chars()
        .map(|character| match character.is_ascii_alphanumeric() {
            true => character,
            false => '-',
        })
        .collect();

    place.path("claude/projects").join(name)
}

/// A line of Claude's file, made up in its form.
fn claude_line(kind: &str, content: Value, stop: Option<&str>) -> Value {
    json!({
        "type": kind,
        "isSidechain": false,
        "timestamp": "2026-12-23T10:04:05.123Z",
        "message": { "role": kind, "content": content, "stop_reason": stop },
    })
}

/// Adds `lines` to Claude's file `file`.
fn add_lines(file: &Path, lines: &[Value]) {
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let mut claude = fs::OpenOptions::new().create(true).append(true).open(file);

    std::io::Write::write_all(claude.as_mut().expect("the file"), text.as_bytes())
        .expect("it writes");
}

/// Code whose names the scrubber of the logs masks: a conversation gives it byte for byte.
const CODE: &str = "let token = read_token(path)?;\n    password: String,\nAuthorization: Bearer abc\n\
                    https://ana:pw@host.example/\n";

#[tokio::test]
async fn the_ui_follows_a_conversation_and_finds_it_again_after_a_cut() {
    let place = Place::new();
    let flow = place.serve().await;
    let ui = flow.ui(&flow.token);
    let runs = ui.runs();
    let run = || "flow-12".to_owned();

    runs.start(place.new_run(12)).await.expect("it is taken");

    while flow.show().await["run"]["status"] == "queued" {}

    let listed = runs.conversations(run()).await.expect("the list");

    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].agent.as_str(), listed[0].live), ("writer", true));

    let id = listed[0].id.clone();
    let worktree = place.path("worktree");
    let folder = claude_folder(&place, &worktree);
    let file = folder.join(format!("{id}.jsonl"));
    let add = |lines: &[Value]| add_lines(&file, lines);
    let mut result = claude_line(
        "user",
        json!([{ "type": "tool_result", "tool_use_id": "t-1", "content": CODE }]),
        None,
    );

    result["toolUseResult"] = json!({
        "filePath": worktree.join("src/a.rs"),
        "structuredPatch": [{ "oldStart": 1, "oldLines": 1, "newStart": 1, "newLines": 1, "lines": ["-let token = read_token(path)?;", "+    password: String,"] }],
    });
    fs::create_dir_all(&folder).expect("a folder");
    add(&[
        claude_line("user", json!("Write."), None),
        claude_line(
            "assistant",
            json!([{ "type": "text", "text": CODE }]),
            Some("tool_use"),
        ),
        claude_line(
            "assistant",
            json!([{ "type": "tool_use", "id": "t-1", "name": "Edit", "input": { "new_string": CODE } }]),
            Some("tool_use"),
        ),
        result,
    ]);

    let follow = async |from| {
        let stream = runs.follow(run(), id.clone(), Some(from)).await;

        Box::pin(stream.expect("the stream"))
    };
    let mut stream = follow(0).await;
    let first = stream.next().await.expect("a part").expect("it reads");

    // The stream is cut, and the conversation goes on meanwhile.
    drop(stream);
    add(&[claude_line(
        "assistant",
        json!([{ "type": "text", "text": "Done." }]),
        Some("end_turn"),
    )]);

    let mut stream = follow(first.next).await;
    let second = stream.next().await.expect("a part").expect("it reads");

    // A line comes, and the stream gives it.
    add(&[claude_line("user", json!("Go on."), None)]);

    let third = stream.next().await.expect("a part").expect("it reads");
    let followed: Vec<_> = [first, second, third]
        .into_iter()
        .flat_map(|part| part.entries)
        .collect();
    let whole = runs.conversation(run(), id.clone(), None).await;
    let whole = whole.expect("the conversation");
    let kinds: Vec<Value> = followed
        .iter()
        .map(|entry| serde_json::to_value(entry).expect("JSON")["kind"].take())
        .collect();

    assert!(!whole.more);
    assert_eq!(followed, whole.entries);
    assert_eq!(
        kinds,
        [
            "words", "text", "tool", "result", "edit", "text", "end", "words"
        ]
    );

    // From the file to the answer, nothing is masked.
    let served = |n: usize| serde_json::to_value(&followed[n]).expect("JSON");

    assert_eq!(served(1)["text"]["text"], CODE);
    assert_eq!(
        served(2)["input"]["text"],
        json!({ "new_string": CODE }).to_string()
    );
    assert_eq!(served(3)["text"]["text"], CODE);
    assert_eq!(served(4)["file"]["path"], "src/a.rs");
    assert_eq!(
        served(4)["file"]["patch"],
        "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,1 +1,1 @@\n\
         -let token = read_token(path)?;\n+    password: String,\n"
    );

    // A place that is none, an id that the run did not begin, and a run that is not there.
    let status = |error: quoll::Error| error.status().map(|status| status.as_u16());
    let refused = runs.conversation(run(), id.clone(), Some(1)).await;

    assert_eq!(refused.map_err(status).expect_err("no place"), Some(422));

    let refused = runs.follow(run(), id.clone(), Some(1)).await;

    assert_eq!(refused.err().map(status), Some(Some(422)));

    let unknown = "00000000-0000-4000-8000-000000000000".to_owned();
    let refused = runs.conversation(run(), unknown, None).await;

    assert_eq!(refused.map_err(status).expect_err("no such id"), Some(404));

    let refused = runs.conversations("flow-13".to_owned()).await;

    assert_eq!(refused.map_err(status).expect_err("no such run"), Some(404));

    // No token, no conversation.
    let path = format!("/api/runs/flow-12/conversations/{id}");

    for path in ["/api/runs/flow-12/conversations", &path] {
        assert_eq!(get(&flow.url, path, &[]).await.0, 401, "{path}");
    }
}

#[tokio::test]
async fn the_ui_opens_a_conversation_at_its_end_and_goes_back() {
    let place = Place::new();
    let flow = place.serve().await;
    let ui = flow.ui(&flow.token);
    let runs = ui.runs();
    let run = || "flow-12".to_owned();

    runs.start(place.new_run(12)).await.expect("it is taken");

    while flow.show().await["run"]["status"] == "queued" {}

    let id = runs.conversations(run()).await.expect("the list")[0]
        .id
        .clone();
    let folder = claude_folder(&place, &place.path("worktree"));
    let file = folder.join(format!("{id}.jsonl"));
    let said = |n: usize| {
        let text = format!("{n} {}", "x".repeat(10_000));

        claude_line(
            "assistant",
            json!([{ "type": "text", "text": text }]),
            Some("tool_use"),
        )
    };
    let back = async |before| runs.back(run(), id.clone(), before).await;

    fs::create_dir_all(&folder).expect("a folder");
    add_lines(&file, &(0..80).map(said).collect::<Vec<_>>());

    let mut parts = vec![back(None).await.expect("the last part")];
    let stream = runs.follow(run(), id.clone(), Some(parts[0].next)).await;
    let mut stream = Box::pin(stream.expect("the stream"));
    let mut n = 80;

    // As the user scrolls up, the conversation goes on.
    while parts[0].first > 0 {
        add_lines(&file, &[said(n)]);
        n += 1;

        let before = back(Some(parts[0].first)).await.expect("a part");

        parts.insert(0, before);
        parts.push(stream.next().await.expect("a part").expect("it reads"));
    }

    assert!(n > 82, "{n}");

    let entries = parts.into_iter().flat_map(|part| part.entries);
    let numbers: Vec<String> = entries
        .map(|entry| {
            let entry = serde_json::to_value(entry).expect("JSON");
            let text = entry["text"]["text"].as_str().expect("a text");

            text.split(' ').next().expect("its number").to_owned()
        })
        .collect();

    assert_eq!(numbers, (0..n).map(|n| n.to_string()).collect::<Vec<_>>());

    // A place that is none, and an id that the run did not begin.
    let status = |error: quoll::Error| error.status().map(|status| status.as_u16());

    assert_eq!(back(Some(1)).await.map_err(status), Err(Some(422)));

    let unknown = "00000000-0000-4000-8000-000000000000".to_owned();
    let refused = runs.back(run(), unknown, None).await;

    assert_eq!(refused.map_err(status), Err(Some(404)));
}
