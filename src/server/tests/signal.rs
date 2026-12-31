//! A flow that a window holds, `Flow::serve` with a stop that stays open, ends on `SIGTERM` all the same: it closes its
//! runs, and lets another flow have them. A process of its own, which the test sends the signal to.

use std::fs;
use std::net::TcpListener;
use std::process::Command;

use flow_server::{Flow, Settings};
use tokio::sync::watch;

use place::Place;

#[expect(dead_code, reason = "the test needs the settings of the place alone")]
mod place;

#[tokio::test]
async fn a_flow_with_a_stop_still_ends_on_sigterm_and_closes_its_runs() {
    let place = Place::new();
    // A free port, for an address that the test calls to know that flow serves.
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

    let settings = || Settings::read(&place.path("flow.toml")).expect("the settings are right");
    let flow = Flow::open(settings()).await.expect("flow has the runs");
    // Kept open: the window is not closed.
    let (_window, stop) = watch::channel(false);
    let served = tokio::spawn(flow.serve(Some(stop)));

    // flow answers once it serves, and takes the signals before that.
    while reqwest::get(format!("http://{address}/api/workflows"))
        .await
        .is_err()
    {
        tokio::task::yield_now().await;
    }

    let killed = Command::new("kill")
        .args(["-TERM", &std::process::id().to_string()])
        .status()
        .expect("kill runs");

    assert!(killed.success());
    served
        .await
        .expect("it ends")
        .expect("flow ends well on SIGTERM");
    // Its runs are closed, and the lock with them.
    Flow::open(settings())
        .await
        .expect("another flow has the runs now");
}
