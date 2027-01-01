//! A flow that is told to stop while an agent starts serves until its runs are closed: the agent that starts may need
//! its tools to begin, and its start is then not lost.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::Command;

use flow_server::{Flow, Settings};
use tokio::sync::watch;

use place::Place;

#[expect(
    dead_code,
    reason = "the test needs the settings and a run of the place alone"
)]
mod place;

#[tokio::test(flavor = "multi_thread")]
async fn a_flow_told_to_stop_serves_until_its_runs_are_closed() {
    let place = Place::new();
    let address = TcpListener::bind("127.0.0.1:0")
        .and_then(|free| free.local_addr())
        .expect("a free port");
    let settings = fs::read_to_string(place.path("flow.toml")).expect("the settings");

    fs::write(
        place.path("flow.toml"),
        settings.replace(
            "listen    = '127.0.0.1:0'",
            &format!("listen    = '{address}'"),
        ),
    )
    .expect("it writes");

    // The made-up Orca holds the start of the agent on it.
    let held = place.path("worktree/held");
    let made = Command::new("mkfifo")
        .arg(&held)
        .status()
        .expect("mkfifo runs");

    assert!(made.success());

    let settings = Settings::read(&place.path("flow.toml")).expect("the settings are right");
    let flow = Flow::open(settings).await.expect("flow has the runs");
    let (stop, stopped) = watch::channel(false);
    let served = tokio::spawn(flow.serve(Some(stopped)));
    let client = reqwest::Client::new();
    let url = format!("http://{address}/api");
    let workflows = || {
        client
            .get(format!("{url}/workflows"))
            .bearer_auth(&place.token)
            .send()
    };

    // flow answers once it serves.
    while workflows().await.is_err() {
        tokio::task::yield_now().await;
    }

    let run = serde_json::to_string(&place.new_run(12)).expect("JSON");
    let started = client
        .post(format!("{url}/runs"))
        .bearer_auth(&place.token)
        .header("content-type", "application/json")
        .body(run)
        .send()
        .await
        .expect("flow answers");

    assert!(started.status().is_success(), "{started:?}");

    // The agent starts, and is held there.
    let pipe = held.clone();
    let said = tokio::task::spawn_blocking(move || {
        let mut line = String::new();

        BufReader::new(fs::File::open(pipe).expect("the pipe"))
            .read_line(&mut line)
            .expect("it reads");
        line
    });

    assert_eq!(said.await.expect("it reads"), "started\n");
    stop.send_replace(true);

    // Told to stop, it still serves: the start is under way.
    let answered = workflows().await.expect("flow still serves");

    assert!(answered.status().is_success(), "{answered:?}");

    let pipe = held.clone();

    tokio::task::spawn_blocking(move || {
        let mut pipe = fs::File::options()
            .write(true)
            .open(pipe)
            .expect("the pipe");

        writeln!(pipe, "go").expect("it writes");
    })
    .await
    .expect("it writes");
    served
        .await
        .expect("it ends")
        .expect("flow ends well once its runs are closed");
    // It serves no more.
    assert!(workflows().await.is_err());
}
