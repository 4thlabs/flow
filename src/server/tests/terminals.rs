//! The terminals of the user, through the program and the client of its routes, as the UI calls them. A process of its
//! own: one test takes its whole log.

use std::fs;
use std::io;
use std::net::TcpListener;
use std::num::NonZeroU16;
use std::path::Path;
use std::pin::Pin;
use std::process::Command;
use std::sync::{Arc, Mutex};

use flow_api::{
    Api, ApiClient, NewTerminal, Runs as _, StartIn, Terminal, TerminalBytes, TerminalEnd,
    TerminalEvent, TerminalSize, Terminals as _,
};
use flow_server::Settings;
use futures_util::{Stream, StreamExt};
use quoll::{Bytes, client};
use serde_json::{Value, json};
use tokio::sync::watch;
use tracing_subscriber::filter::LevelFilter;

use place::{Caller, Flow, Place};

#[expect(dead_code, reason = "the tests need a part of the place alone")]
mod place;

/// A shell with no file of the user's.
const SHELL: (&str, &str) = ("SHELL", "/bin/sh");

fn size(columns: u16, rows: u16) -> TerminalSize {
    let cells = |count| NonZeroU16::new(count).expect("a size is not 0");

    TerminalSize {
        columns: cells(columns),
        rows: cells(rows),
    }
}

fn in_folder(folder: &Path) -> NewTerminal {
    NewTerminal {
        start_in: StartIn::Folder(folder.display().to_string()),
        size: size(80, 24),
    }
}

fn in_run(run: &str) -> NewTerminal {
    NewTerminal {
        start_in: StartIn::Run(run.to_owned()),
        size: size(80, 24),
    }
}

/// A terminal in the folder `worktree` of `place`.
async fn open(ui: &ApiClient, place: &Place) -> Terminal {
    let new = in_folder(&place.path("worktree"));

    ui.terminals().open(new).await.expect("it opens")
}

/// The output of a terminal, followed as the UI does.
struct Followed {
    events: Pin<Box<dyn Stream<Item = quoll::Result<TerminalEvent>>>>,
    /// What it gave since it is followed.
    read: Vec<u8>,
    /// The place after the last byte that it gave.
    next: u64,
}

impl Followed {
    async fn from(ui: &ApiClient, terminal: &Terminal, from: Option<u64>) -> Self {
        let events = ui.terminals().follow(terminal.id.clone(), from).await;

        Self {
            events: Box::pin(events.expect("the stream")),
            read: Vec::new(),
            next: from.unwrap_or(0),
        }
    }

    /// The end, when the next event is it.
    async fn event(&mut self) -> Option<TerminalEnd> {
        let event = self.events.next().await.expect("an event before the end");

        match event.expect("it reads") {
            TerminalEvent::Output { place, bytes } => {
                assert_eq!(place, self.next, "a byte is missed, or given twice");

                self.next += bytes.0.len() as u64;
                self.read.extend(bytes.0);
                None
            }
            TerminalEvent::Skipped { place, .. } => panic!("it skips to {place}"),
            TerminalEvent::End { end } => Some(end),
        }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.read).into_owned()
    }

    /// Reads until `text` was printed.
    async fn until(&mut self, text: &str) {
        while !self.text().contains(text) {
            assert_eq!(self.event().await, None, "{}", self.text());
        }
    }

    /// Reads until the program ends, which ends the stream.
    async fn end(&mut self) -> TerminalEnd {
        let end = loop {
            if let Some(end) = self.event().await {
                break end;
            }
        };

        assert!(self.events.next().await.is_none());
        end
    }
}

async fn write(ui: &ApiClient, terminal: &Terminal, text: &str) -> quoll::Result<()> {
    let bytes = Bytes::new(text.as_bytes());

    ui.terminals().write(terminal.id.clone(), bytes).await
}

/// Types `line` in `terminal`, then Enter.
async fn type_line(ui: &ApiClient, terminal: &Terminal, line: &str) {
    write(ui, terminal, &format!("{line}\n"))
        .await
        .expect("it is typed");
}

/// The process of the shell of `terminal`, which says it itself.
async fn process(ui: &ApiClient, terminal: &Terminal) -> String {
    let mut output = Followed::from(ui, terminal, None).await;

    type_line(ui, terminal, "echo \"<$$>\"").await;

    loop {
        let text = output.text();
        let said = text.rsplit_once('>').map(|(before, _)| before);
        let said = said.and_then(|before| Some(before.rsplit_once('<')?.1));

        if let Some(process) = said.filter(|said| said.parse::<u32>().is_ok()) {
            return process.to_owned();
        }

        output.event().await;
    }
}

fn runs(process: &str) -> bool {
    Path::new("/proc").join(process).exists()
}

fn status<T>(answer: quoll::Result<T>) -> u16 {
    let error = answer.err().expect("it is refused");

    error.status().expect("a status").as_u16()
}

#[tokio::test]
async fn a_terminal_is_left_and_found_again_then_closed() {
    let place = Place::new();
    let flow = place.serve_with(&[SHELL]).await;
    let ui = flow.ui(&flow.token);
    let terminal = open(&ui, &place).await;
    let process = process(&ui, &terminal).await;
    let mut first = Followed::from(&ui, &terminal, None).await;

    type_line(&ui, &terminal, "echo \"$((40 + 2)) first\"").await;
    first.until("42 first").await;

    // The stream is cut, and the program prints meanwhile.
    let Followed { read, next, .. } = first;

    type_line(&ui, &terminal, "echo \"$((50 + 3)) meanwhile\"").await;

    // The page is loaded again.
    let ui = flow.ui(&flow.token);

    let found = ui.terminals().list().await.expect("the list");
    let [Terminal { printed, .. }] = found[..] else {
        panic!("{found:?}");
    };

    // What was read was printed before.
    assert!(printed >= next);
    assert_eq!(
        found,
        [Terminal {
            printed,
            ..terminal.clone()
        }]
    );

    let mut again = Followed::from(&ui, &terminal, Some(next)).await;

    again.until("53 meanwhile").await;
    type_line(&ui, &terminal, "echo \"$((60 + 4)) last\"").await;
    again.until("64 last").await;

    let mut whole = Followed::from(&ui, &terminal, None).await;

    while whole.next < again.next {
        whole.event().await;
    }

    let parts = [read, again.read.clone()].concat();

    assert_eq!(
        String::from_utf8_lossy(&parts),
        String::from_utf8_lossy(&whole.read[..parts.len()])
    );
    assert!(runs(&process));

    // The close answers once the program has ended, and who follows it is told.
    ui.terminals()
        .close(terminal.id.clone())
        .await
        .expect("it closes");

    assert!(!runs(&process));
    // A shell that waits for a line gets the signal, or sees the end of its input: whichever comes first.
    assert!(matches!(
        again.end().await,
        TerminalEnd::Signal(1) | TerminalEnd::Code(0)
    ));
    assert_eq!(ui.terminals().list().await.expect("the list"), []);
}

#[tokio::test]
async fn a_shell_starts_in_the_worktree_of_a_run_and_its_end_is_told() {
    let place = Place::new();
    let flow = place.serve_with(&[SHELL]).await;
    let ui = flow.ui(&flow.token);

    ui.runs()
        .start(place.new_run(12))
        .await
        .expect("it is taken");

    let new = NewTerminal {
        size: size(100, 40),
        ..in_run("flow-12")
    };
    let terminal = ui.terminals().open(new).await.expect("it opens");
    let worktree = place.path("worktree").display().to_string();
    let mut output = Followed::from(&ui, &terminal, None).await;

    assert_eq!(
        (terminal.run.as_deref(), terminal.folder.as_str()),
        (Some("flow-12"), worktree.as_str())
    );

    type_line(&ui, &terminal, "echo \"in:$(pwd) $(stty size)\"").await;
    output.until(&format!("in:{worktree} 40 100")).await;

    let id = || terminal.id.clone();
    let resized = ui.terminals().resize(id(), size(120, 50)).await;

    resized.expect("it takes the size");
    type_line(&ui, &terminal, "echo \"now:$(stty size)\"").await;
    output.until("now:50 120").await;

    type_line(&ui, &terminal, "exit 3").await;
    assert_eq!(output.end().await, TerminalEnd::Code(3));

    // It stays in the list, and is read, until it is closed.
    let ended = Terminal {
        size: size(120, 50),
        printed: output.next,
        end: Some(TerminalEnd::Code(3)),
        ..terminal.clone()
    };

    assert_eq!(ui.terminals().list().await.expect("the list"), [ended]);

    let mut late = Followed::from(&ui, &terminal, None).await;

    assert_eq!(late.end().await, TerminalEnd::Code(3));
    assert_eq!(late.read, output.read);

    assert_eq!(status(write(&ui, &terminal, "x").await), 409);
    ui.terminals().close(id()).await.expect("it is taken away");
    assert_eq!(ui.terminals().list().await.expect("the list"), []);
}

#[tokio::test]
async fn a_page_loaded_again_skips_what_is_not_kept_and_gets_its_modes() {
    let place = Place::new();
    let flow = place.serve_with(&[SHELL]).await;
    let ui = flow.ui(&flow.token);
    let terminal = open(&ui, &place).await;

    assert_eq!(terminal.printed, 0);

    // The program ends with the shell, which it replaces.
    type_line(
        &ui,
        &terminal,
        "exec sh -c \"printf '\\033[?1049h\\033[?2004l\\033[?2004h'; seq 1 300000\"",
    )
    .await;

    let printed = loop {
        let found = ui.terminals().list().await.expect("the list");

        if found[0].end.is_some() {
            break found[0].printed;
        }
    };
    let follow = ui.terminals().follow(terminal.id.clone(), None).await;
    let mut events = Box::pin(follow.expect("the stream"));
    let first = events.next().await.expect("an event").expect("it reads");
    let TerminalEvent::Skipped { place, restore } = first else {
        panic!("{first:?}");
    };

    // At least the last MiB is kept, and a quarter more at most.
    assert!((1 << 20..=5 << 18).contains(&(printed - place)));
    assert!(
        String::from_utf8_lossy(&restore.0).ends_with("\x1b[?1049h\x1b[?2004h"),
        "{}",
        String::from_utf8_lossy(&restore.0).escape_debug()
    );

    // The rest comes as from any other place.
    let mut output = Followed {
        events,
        read: Vec::new(),
        next: place,
    };

    assert_eq!(output.end().await, TerminalEnd::Code(0));
    assert_eq!(output.next, printed);
    assert!(output.text().ends_with("299999\r\n300000\r\n"));
}

#[tokio::test]
async fn what_cannot_be_done_says_why() {
    let place = Place::new();
    let flow = place.serve_with(&[SHELL]).await;
    let ui = flow.ui(&flow.token);
    let terminals = ui.terminals();
    let none = || "00000000-0000-4000-8000-000000000000".to_owned();

    assert_eq!(status(terminals.follow(none(), None).await), 404);
    assert_eq!(
        status(terminals.write(none(), Bytes::new(*b"x")).await),
        404
    );
    assert_eq!(status(terminals.resize(none(), size(1, 1)).await), 404);
    assert_eq!(status(terminals.close(none()).await), 404);

    // The second run waits for the place of the first one, with no worktree yet.
    let waits = flow_api::NewRun {
        worktree: None,
        ..place.new_run(13)
    };

    for run in [place.new_run(12), waits] {
        ui.runs().start(run).await.expect("it is taken");
    }

    assert_eq!(status(terminals.open(in_run("flow-99")).await), 404);
    assert_eq!(status(terminals.open(in_run("flow-13")).await), 409);

    fs::rename(place.path("worktree"), place.path("moved")).expect("it moves");
    assert_eq!(status(terminals.open(in_run("flow-12")).await), 409);

    for folder in [
        Path::new("worktree"),
        Path::new(""),
        &place.path("none"),
        &place.path("flow.toml"),
    ] {
        let refused = terminals.open(in_folder(folder)).await;

        assert_eq!(status(refused), 422, "{}", folder.display());
    }

    assert_eq!(terminals.list().await.expect("the list"), []);

    let terminal = terminals.open(in_folder(&place.path("moved"))).await;
    let terminal = terminal.expect("it opens");
    let beyond = terminals.follow(terminal.id.clone(), Some(1 << 40)).await;

    assert_eq!(status(beyond), 422);

    // What the types of the client cannot say.
    let put = |body: String| {
        reqwest::Client::new()
            .put(format!("{}/api/terminals/{}/size", flow.url, terminal.id))
            .header("authorization", format!("Bearer {}", flow.token))
            .header("content-type", "application/json")
            .body(body)
            .send()
    };
    let flat = put(json!({"columns": 0, "rows": 24}).to_string()).await;

    assert_eq!(flat.expect("it answers").status(), 400);

    let long = "x".repeat((1 << 20) + 1);

    let refused = write(&ui, &terminal, &long)
        .await
        .expect_err("it is too long");

    // flow answers before it has read it all: the connection may be cut before the client reads why.
    assert!(
        refused.status().is_none_or(|status| status == 413),
        "{refused}"
    );
}

#[tokio::test]
async fn nobody_opens_a_terminal_without_the_token_nor_from_another_site() {
    let place = Place::new();
    let flow = place.serve_with(&[SHELL]).await;
    let bearer = format!("Bearer {}", flow.token);
    let folder = place.path("worktree").display().to_string();
    let new = json!({"start_in": {"folder": folder}, "size": {"columns": 80, "rows": 24}});
    let post = async |flow: &Flow, headers: &[(&str, &str)]| {
        let mut request = reqwest::Client::new()
            .post(format!("{}/api/terminals", flow.url))
            .header("content-type", "application/json")
            .body(new.to_string());

        for (name, value) in headers {
            request = request.header(*name, *value);
        }

        request.send().await.expect("it answers").status().as_u16()
    };
    let right = ("authorization", bearer.as_str());

    for (headers, expected) in [
        (&[][..], 401),
        (&[("authorization", "Bearer a-wrong-one")], 401),
        (&[right, ("origin", "https://example.com")], 403),
        (&[right, ("sec-fetch-site", "cross-site")], 403),
        (&[right, ("host", "evil.example")], 403),
    ] {
        assert_eq!(post(&flow, headers).await, expected, "{headers:?}");
    }

    let ui = flow.ui(&flow.token);

    assert_eq!(ui.terminals().list().await.expect("the list"), []);
    assert_eq!(post(&flow, &[right]).await, 200);

    // A flow with no token in its settings has no terminal for anybody.
    let other = Place::new();

    other.forget_token();

    let other = other.serve_with(&[SHELL]).await;

    assert_eq!(post(&other, &[right]).await, 401);
    assert_eq!(post(&other, &[]).await, 401);
    assert_eq!(status(other.ui("x").terminals().list().await), 401);
}

#[tokio::test]
async fn a_terminal_is_no_tool() {
    let flow = Place::new().serve().await;

    for caller in [
        Caller::Maintainer,
        Caller::Agent(Some(("flow-12", "1-write"))),
    ] {
        let listed = flow.ask(caller, "tools/list", json!({})).await;
        let tools = flow.tools(caller).await;

        assert!(!tools.is_empty());
        assert!(
            !tools.iter().any(|name| name.contains("terminals")),
            "{listed}"
        );

        for name in ["terminals_open", "terminals_write", "terminals_list"] {
            let called = flow.ask(caller, "tools/call", json!({"name": name, "arguments": {}}));

            // An error of the protocol, with no result: no such tool.
            assert_eq!(called.await, Value::Null, "{name}");
        }
    }
}

#[tokio::test]
async fn a_shell_gets_no_token_and_nothing_of_the_terminal_of_flow() {
    let place = Place::new();

    place.add_settings("\n[forges.'github.com']\ntoken_env = 'FLOW_TEST_FORGE'\n");

    let without = [
        "FLOW_TOKEN",
        "FLOW_TEST_FORGE",
        "COLUMNS",
        "LINES",
        "TERM_PROGRAM",
        "TERM_PROGRAM_VERSION",
        "ORCA_TERMINAL_HANDLE",
        "ORCA_PANE_KEY",
        "ORCA_TAB_ID",
        "ORCA_WORKTREE_ID",
        "ORCA_WORKSPACE_ID",
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
        "GIT_ICASE_PATHSPECS",
    ];
    let mut variables = vec![SHELL, ("FLOW_TEST_KEPT", "kept")];

    variables.extend(without.map(|name| (name, "1")));

    let flow = place.serve_with(&variables).await;
    let ui = flow.ui(&flow.token);
    let terminal = open(&ui, &place).await;
    let mut output = Followed::from(&ui, &terminal, None).await;

    // The shell ends then: another count fails the test, rather than have it wait.
    type_line(
        &ui,
        &terminal,
        &format!(
            "echo \"<$(env | grep -c -E '^({})=')$FLOW_TEST_KEPT>\"; exit",
            without.join("|")
        ),
    )
    .await;
    output.until("<0kept>").await;
}

#[tokio::test]
async fn the_terminals_end_with_flow() {
    let place = Place::new();
    let mut flow = place.serve_with(&[SHELL]).await;
    let ui = flow.ui(&flow.token);
    let mut processes = Vec::new();

    for _ in 0..2 {
        let terminal = open(&ui, &place).await;

        processes.push(process(&ui, &terminal).await);
    }

    assert!(processes.iter().all(|process| runs(process)));

    // A program that takes some time to end well has it, before flow ends.
    let slow = open(&ui, &place).await;
    let mut output = Followed::from(&ui, &slow, None).await;

    type_line(
        &ui,
        &slow,
        "exec sh -c \"trap 'sleep 0.3; echo bye > bye; exit' HUP; echo \\$((1 + 1)) ready; while :; do read x; done\"",
    )
    .await;
    output.until("2 ready").await;

    let killed = Command::new("kill")
        .arg("-TERM")
        .arg(flow.program.id().expect("it runs").to_string())
        .status();

    assert!(killed.expect("kill runs").success());
    assert!(flow.program.wait().await.expect("it stops").success());
    assert!(!processes.iter().any(|process| runs(process)));
    assert!(place.path("worktree/bye").exists());

    // The next flow knows none.
    let flow = place.serve_with(&[SHELL]).await;

    assert_eq!(
        flow.ui(&flow.token).terminals().list().await.expect("it"),
        []
    );
}

/// The log of the process, which each clone writes to.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("the log").extend(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The forms in which `text` could be in a log: as it is, as a list of bytes, and in base64, wherever it begins in what
/// is encoded.
fn forms(text: &str) -> Vec<String> {
    let list = format!("{:?}", text.as_bytes());
    let encoded = (0..3).map(|before| {
        let bytes = [vec![b' '; before], text.as_bytes().to_vec()].concat();
        let base64 = serde_json::to_string(&TerminalBytes(bytes)).expect("it is JSON");

        // Without its quotes, and its first and last characters, which take a part of what is around.
        base64[5..base64.len() - 5].to_owned()
    });

    [text.to_owned(), list[1..list.len() - 1].to_owned()]
        .into_iter()
        .chain(encoded)
        .collect()
}

#[tokio::test]
async fn what_goes_through_a_terminal_is_in_no_log() {
    let log = Log::default();
    let writer = log.clone();

    // The server and the client of the test are both in this process, at their most talkative.
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_max_level(LevelFilter::TRACE)
            .with_writer(move || writer.clone())
            .finish(),
    )
    .expect("no other test takes the log");

    let place = Place::new();
    let free = TcpListener::bind("127.0.0.1:0").and_then(|free| free.local_addr());
    let address = free.expect("a free port");
    let file = place.path("flow.toml");
    let settings = fs::read_to_string(&file).expect("the settings");

    fs::write(&file, settings.replace("127.0.0.1:0", &address.to_string())).expect("it writes");

    let settings = Settings::read(&file).expect("the settings are right");
    let flow = flow_server::Flow::open(settings).await.expect("it opens");
    let (stop, stopped) = watch::channel(false);
    // It listens already: a call waits until it serves.
    let served = tokio::spawn(flow.serve(Some(stopped)));
    let ui = client::builder()
        .with(client::bearer(place.token.clone()))
        .build::<Api>(&*format!("http://{address}"))
        .expect("a client");
    let terminal = open(&ui, &place).await;
    let mut output = Followed::from(&ui, &terminal, None).await;

    // What is printed is not what is typed.
    type_line(
        &ui,
        &terminal,
        "printf '%s%s\\n' PrintedMarkerOf FlowNumber4711; : TypedMarkerOfFlowNumber4712",
    )
    .await;
    output.until("PrintedMarkerOfFlowNumber4711").await;
    write(&ui, &terminal, "exit\n").await.expect("it is typed");
    output.end().await;
    // Refused, with an error that is logged.
    assert_eq!(
        status(write(&ui, &terminal, "TypedMarkerOfFlowNumber4712").await),
        409
    );

    stop.send_replace(true);
    served.await.expect("it ends").expect("flow ends well");

    let log = String::from_utf8_lossy(&log.0.lock().expect("the log")).into_owned();

    assert!(
        log.contains("TRACE") && log.contains("/api/terminals"),
        "{log}"
    );

    for marker in [
        "PrintedMarkerOfFlowNumber4711",
        "TypedMarkerOfFlowNumber4712",
    ] {
        for form in forms(marker) {
            assert!(!log.contains(&form), "{form} is in the log");
        }
    }
}
