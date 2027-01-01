//! [`Process`], the runner whose agents are processes of flow: each one talks on its input and its output, a line of JSON
//! for each message and each event, in the dialect of its program.

use std::collections::{BTreeMap, VecDeque};
use std::fs::TryLockError;
use std::io::{self, Write as _};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use flow_api::ConversationPart;
use quoll_redact::Scrubbed;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::sync::{Mutex as AsyncMutex, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, timeout};
use uuid::Uuid;

use super::dialect::{self, Event};
use super::{Runner, RunnerError, Start, transcript};
use crate::conversation::Reading;
use crate::git::{self, GitError};
use crate::orca::CALLER;
use crate::workflow::Cli;

/// How much of the end of what an agent writes on its errors is kept, for when it fails.
const KEPT: usize = 64 * 1024;

/// The longest line of an agent that is read. A longer one is left out, as no event is so long.
const LONGEST_LINE: usize = 8 * 1024 * 1024;

/// How many lines of the end of what an agent wrote on its errors say why it ended, and how many bytes at most.
const TAIL: (usize, usize) = (5, 1000);

/// How many graces the end of an agent takes at most, once its process has ended: those of the end of its group, and the
/// one of its last lines.
const ENDS: u32 = 4;

/// The time between two looks at a group of processes that was asked to end.
const LOOK: Duration = Duration::from_millis(50);

/// The variable of the environment that marks each process of an agent, with the id of its conversation: what it
/// starts inherits it, in another group or session too, and under another parent once it is gone. Claude runs each
/// command in a session of its own, out of the reach of its group.
const MARK: &str = "FLOW_AGENT";

/// The runner that starts each agent as a process of flow, in a process group of its own, in its worktree, and talks to
/// it on its input and its output. Its agents end with flow: [`Process::close`] stops them.
///
/// It keeps a file for each agent in its folder while its group runs, to stop it at the next start of flow when flow did
/// not stop it, such as after a crash. [`Process::new`] does so, before any run is opened: no agent runs twice.
#[derive(Debug, Clone)]
pub struct Process(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    folder: PathBuf,
    tools: String,
    turns: String,
    /// The folder where it makes the worktrees, when it makes them.
    worktrees: Option<PathBuf>,
    /// Each repository, by its name on the forge, at its path.
    repos: BTreeMap<String, PathBuf>,
    options: Options,
    /// The agents that this flow started, until they are stopped.
    agents: Mutex<BTreeMap<Key, Arc<Live>>>,
    /// The lock of its folder, which keeps any other flow out of it, until [`Process::close`] gives it up.
    lock: Mutex<Option<std::fs::File>>,
}

/// What [`Process`] can be told, beside its folders.
#[derive(Debug, Clone)]
pub struct Options {
    /// The program to start in place of the one of the `cli` of each agent, such as its path. `None` for its own, found
    /// in the `PATH`.
    pub program: Option<PathBuf>,
    /// The longest that a message takes to reach an agent. One that does not read it is stopped, as its input may then
    /// hold half of it.
    pub write: Duration,
    /// The longest before an agent has begun its conversation, its first prompt written.
    pub start: Duration,
    /// The time that a group of processes has to end once it is asked, before it is killed.
    pub grace: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            program: None,
            write: Duration::from_secs(30),
            // A minute, and the 30 s that Claude waits for its MCP servers.
            start: Duration::from_secs(90),
            grace: Duration::from_secs(5),
        }
    }
}

/// An agent of [`Process`], which its file in the folder of the runner holds too. It is known by its process and the
/// moment it started, as the system gives a pid again.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Spawned {
    /// The id of its conversation.
    pub id: Uuid,
    /// Its process, which leads its group: the group has the same id.
    pub pid: u32,
    /// When its process started, as `ps -o lstart=` says it.
    pub started: String,
    /// The name of its conversation.
    pub conversation: String,
    /// Its worktree.
    pub worktree: PathBuf,
}

/// What finds an agent among those that this flow started.
type Key = (u32, String);

/// An agent that this flow started.
#[derive(Debug)]
struct Live {
    spawned: Spawned,
    cli: Cli,
    /// One message at a time: two would mix their lines. `None` once its process has ended.
    stdin: AsyncMutex<Option<ChildStdin>>,
    state: Mutex<State>,
    /// What its program says once it has begun.
    init: watch::Sender<Option<Init>>,
    /// Why it ended, once its group is gone.
    ended: watch::Sender<Option<String>>,
}

#[derive(Debug, Default)]
struct State {
    /// Whether its turn ended, and no message was written since.
    at_rest: bool,
    /// What last went wrong, as its program says.
    failed: Option<String>,
    /// What its program said, on its output or its errors, when it had no conversation of the id that it was told to go
    /// on with.
    no_conversation: Option<String>,
    /// The end of what it wrote on its errors.
    stderr: Stderr,
}

/// The end of what an agent wrote on its errors, scrubbed as it comes, before any cut: a cut could part a secret from
/// the name that tells it, such as `Bearer`.
#[derive(Debug, Default)]
struct Stderr {
    /// Its last lines, scrubbed, without their end.
    lines: VecDeque<Vec<u8>>,
    /// The bytes of `lines`.
    size: usize,
    /// The line under way, as it came, or scrubbed once it was too long.
    partial: Vec<u8>,
}

#[derive(Debug, Clone)]
struct Init {
    failed: Vec<(String, String)>,
    key: Option<String>,
}

impl Process {
    /// The runner whose folder is `folder`, which is created when it is not there. The agents get their tools of flow at
    /// the URL `tools`, and tell the end of their turns at the URL `turns`, followed by `/` and the name of the
    /// conversation. It makes the worktrees in `worktrees`, from the repositories of `repos`, each by its name on the
    /// forge, such as `4thlabs/flow`, at its path. With no `worktrees`, or a repository that `repos` does not have, it
    /// makes none: it still stops what an earlier flow left, and runs the agents of a worktree that is given.
    ///
    /// It first stops each agent that an earlier flow left, as its folder tells: once this is done, no agent of an earlier
    /// flow runs.
    ///
    /// # Errors
    ///
    /// When the folder cannot be read or written, another flow has it, or an agent that an earlier flow left cannot be
    /// stopped.
    pub async fn new(
        folder: PathBuf,
        tools: impl Into<String>,
        turns: impl Into<String>,
        worktrees: Option<PathBuf>,
        repos: BTreeMap<String, PathBuf>,
    ) -> Result<Self, RunnerError> {
        let urls = (tools.into(), turns.into());

        Self::with(folder, urls, worktrees, repos, Options::default()).await
    }

    /// As [`Process::new`], with `options`, and the URLs `tools` and `turns` in `urls`.
    ///
    /// # Errors
    ///
    /// As [`Process::new`].
    pub async fn with(
        folder: PathBuf,
        urls: (String, String),
        worktrees: Option<PathBuf>,
        repos: BTreeMap<String, PathBuf>,
        options: Options,
    ) -> Result<Self, RunnerError> {
        let in_folder = |error: io::Error| no_answer(&folder, &error);

        tokio::fs::create_dir_all(&folder)
            .await
            .map_err(in_folder)?;

        let lock = tokio::fs::File::create(folder.join("lock"))
            .await
            .map_err(in_folder)?
            .into_std()
            .await;

        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(RunnerError::Refused {
                    code: "folder_taken".to_owned(),
                    message: format!("another flow has {}", folder.display()),
                });
            }
            Err(TryLockError::Error(error)) => return Err(in_folder(error)),
        }

        reap(&folder, options.grace, "ps").await?;

        let (tools, turns) = urls;

        Ok(Self(Arc::new(Inner {
            folder,
            tools,
            turns,
            worktrees,
            repos,
            options,
            agents: Mutex::default(),
            lock: Mutex::new(Some(lock)),
        })))
    }

    /// Stops every agent that runs, and returns once each one has ended, or could not be stopped. It then gives its
    /// folder up, for the next flow, and starts no other agent: the file of one that could not be stopped stays, and the
    /// next flow stops it.
    pub async fn close(&self) {
        // First: no agent starts while the others stop.
        let lock = self
            .0
            .lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();

        let running: Vec<Spawned> = self
            .agents()
            .values()
            .filter(|live| live.is_running())
            .map(|live| live.spawned.clone())
            .collect();
        let mut stops = tokio::task::JoinSet::new();

        for spawned in running {
            let process = self.clone();

            stops.spawn(async move { (process.stop(&spawned).await, spawned) });
        }

        while let Some(stopped) = stops.join_next().await {
            match stopped {
                Ok((Ok(()), _)) => {}
                Ok((Err(error), spawned)) => {
                    let conversation = &spawned.conversation;

                    tracing::error!("the agent of {conversation} may still run: {error}");
                }
                Err(error) => tracing::error!("a stop of an agent failed: {error}"),
            }
        }

        drop(lock);
    }

    fn agents(&self) -> MutexGuard<'_, BTreeMap<Key, Arc<Live>>> {
        // The map is whole at each step, whatever panicked.
        self.0.agents.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn live(&self, spawned: &Spawned) -> Option<Arc<Live>> {
        self.agents().get(&key(spawned)).cloned()
    }

    /// Writes the first prompt to `live`, and waits until it has begun. Else says why.
    async fn begun(&self, live: &Live, prompt: &str) -> Result<(), String> {
        let message = dialect::of(live.cli).message(prompt);
        let (mut init, mut ended) = (live.init.subscribe(), live.ended.subscribe());
        let begins = async {
            // One that ends at once may not read it: its end says why.
            if let Err(error) = live.write(&message).await {
                tracing::debug!("the first prompt did not reach the agent: {error}");
            }

            tokio::select! {
                init = init.wait_for(Option::is_some) => Ok(init.map(|init| init.clone()).ok().flatten()),
                why = ended.wait_for(Option::is_some) => Err(why.map(|why| why.clone()).ok().flatten()),
            }
        };
        let limit = self.0.options.start;

        let init = match timeout(limit, begins).await {
            Err(_) => return Err(format!("it did not begin in {limit:?}")),
            Ok(Err(why)) => {
                let why = why.unwrap_or_default();

                return Err(format!("it ended at once: {why}"));
            }
            Ok(Ok(init)) => init.expect("it waited for it"),
        };

        // It would have no tool to report with.
        if let Some((_, status)) = init.failed.iter().find(|(name, _)| name == "flow") {
            return Err(format!("its MCP server of flow did not start: {status}"));
        }

        // A program that is not in a terminal may take an API key where a terminal asks first.
        let (conversation, key) = (&live.spawned.conversation, init.key.as_deref());

        tracing::info!("the agent of {conversation} has begun, its key from {key:?}");
        Ok(())
    }
}

impl Runner for Process {
    type Session = Spawned;

    async fn make_worktree(&self, repo: &str, name: &str) -> Result<PathBuf, RunnerError> {
        let refused = |message: String| RunnerError::Refused {
            code: "no_worktree".to_owned(),
            message,
        };
        let Some(path) = self.0.repos.get(repo) else {
            return Err(refused(format!(
                "flow knows no repository {repo} on this machine"
            )));
        };
        let Some(worktrees) = &self.0.worktrees else {
            return Err(refused("flow has no folder for the worktrees".to_owned()));
        };

        tokio::fs::create_dir_all(worktrees)
            .await
            .map_err(|error| refused(format!("{}: {error}", worktrees.display())))?;

        let made = git::add_worktree(path, worktrees, name).await;

        made.map_err(|GitError(why)| refused(why))
    }

    async fn remove_worktree(&self, worktree: &Path) -> Result<(), RunnerError> {
        let removed = git::remove_worktree(worktree).await;

        removed.map_err(|GitError(why)| RunnerError::Refused {
            code: "worktree_stays".to_owned(),
            message: why,
        })
    }

    async fn start(&self, start: Start<'_>) -> Result<Spawned, RunnerError> {
        let is_closed = self
            .0
            .lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_none();

        if is_closed {
            return Err(RunnerError::Start(
                "flow stops: it starts no agent".to_owned(),
            ));
        }

        let prompt = read_files(&start).await?;
        let dialect = dialect::of(start.agent.cli);
        let (program, args) = dialect.command(&start, &self.0.tools, &self.0.turns)?;
        let program = self
            .0
            .options
            .program
            .clone()
            .map_or(program, PathBuf::into_os_string);
        let mut command = Command::new(&program);

        // A group of its own, which its stop ends whole, with what it started. Its end is its stop: not a drop.
        command
            .args(args)
            .current_dir(start.worktree)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);

        // They would tie it to the terminal of Orca that flow was started from.
        for name in CALLER {
            command.env_remove(name);
        }

        command.env(MARK, start.id.to_string());

        let shown = Path::new(&program).display().to_string();
        let mut child = command
            .spawn()
            .map_err(|error| RunnerError::Start(format!("{shown} did not start: {error}")))?;
        let pid = child
            .id()
            .expect("a child that is not waited for has its id");
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
            unreachable!("the three are piped");
        };
        let grace = self.0.options.grace;
        let file = self.0.folder.join(format!("{}.json", start.id));

        // Its file is there before any other step: after a crash of flow, the next one stops it.
        let kept = async {
            let started = start_time(pid).await.ok_or("it ended at once")?;
            let spawned = Spawned {
                id: start.id,
                pid,
                started,
                conversation: start.conversation.to_owned(),
                worktree: start.worktree.to_owned(),
            };
            let text = serde_json::to_vec(&spawned).expect("a session is JSON");

            crate::run::replace(&file, text)
                .await
                .map_err(|error| format!("{}: {error}", file.display()))?;

            Ok::<_, String>(spawned)
        };
        let spawned = match kept.await {
            Ok(spawned) => spawned,
            Err(why) => {
                // Waited for meanwhile: a leader that is not would stay in its group, as a zombie.
                let (ended, _) =
                    tokio::join!(end_group(pid, grace), timeout(grace * 3, child.wait()));

                ended?;

                return Err(RunnerError::Start(why));
            }
        };
        let live = Arc::new(Live {
            spawned: spawned.clone(),
            cli: start.agent.cli,
            stdin: AsyncMutex::new(Some(stdin)),
            state: Mutex::default(),
            init: watch::Sender::default(),
            ended: watch::Sender::default(),
        });
        let readers = [
            tokio::spawn(read_out(stdout, Arc::clone(&live))),
            tokio::spawn(read_err(stderr, Arc::clone(&live))),
        ];

        tokio::spawn(wait(child, Arc::clone(&live), readers, file, grace));

        {
            let mut agents = self.agents();

            // An earlier process of the conversation, which ended on its own, is past.
            agents.retain(|_, earlier| earlier.is_running() || earlier.spawned.id != spawned.id);
            agents.insert(key(&spawned), Arc::clone(&live));
        }

        let Err(why) = self.begun(&live, &prompt).await else {
            return Ok(spawned);
        };

        // A start error says that the agent does not run.
        if let Err(error) = self.stop(&spawned).await {
            return Err(RunnerError::NoAnswer(format!(
                "the agent did not start: {why}; and it may still be there: {error}"
            )));
        }

        // On a resume, a start error says that the conversation is lost, and a new one takes its place: only when the
        // program says so. A timeout, or a server that did not start, costs no conversation.
        let has_it = start.resume && live.state().no_conversation.is_none();

        match has_it {
            true => Err(RunnerError::NoAnswer(format!(
                "the agent did not go on with its conversation: {why}"
            ))),
            false => Err(RunnerError::Start(why)),
        }
    }

    /// Only an agent of this flow: those of an earlier one were stopped when it started.
    async fn find(
        &self,
        worktree: &Path,
        conversation: &str,
    ) -> Result<Option<Spawned>, RunnerError> {
        let agents = self.agents();
        let found = agents.values().find(|live| {
            live.is_running()
                && live.spawned.worktree == worktree
                && live.spawned.conversation == conversation
        });

        Ok(found.map(|live| live.spawned.clone()))
    }

    async fn send(&self, spawned: &Spawned, text: &str) -> Result<(), RunnerError> {
        let Some(live) = self.live(spawned).filter(|live| live.is_running()) else {
            return Err(RunnerError::NoAnswer("the agent has ended".to_owned()));
        };
        let message = dialect::of(live.cli).message(text);
        let limit = self.0.options.write;

        live.state().at_rest = false;

        match timeout(limit, live.write(&message)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(RunnerError::NoAnswer(format!(
                "the text did not reach the agent: {error}"
            ))),
            Err(_) => {
                // Its input may hold half of the text, which would spoil the next one.
                let stopped = match self.stop(spawned).await {
                    Ok(()) => String::new(),
                    Err(error) => format!(", and it may still run: {error}"),
                };

                Err(RunnerError::NoAnswer(format!(
                    "the agent did not read the text in {limit:?}: it was stopped{stopped}"
                )))
            }
        }
    }

    async fn is_running(&self, spawned: &Spawned) -> Result<bool, RunnerError> {
        Ok(self.live(spawned).is_some_and(|live| live.is_running()))
    }

    async fn is_at_rest(&self, spawned: &Spawned) -> Result<bool, RunnerError> {
        match self.live(spawned).filter(|live| live.is_running()) {
            Some(live) => Ok(live.state().at_rest),
            None => Err(RunnerError::NoAnswer("the agent has ended".to_owned())),
        }
    }

    async fn ended(&self, spawned: &Spawned) -> Result<(), RunnerError> {
        let Some(live) = self.live(spawned) else {
            return Ok(());
        };
        let mut ended = live.ended.subscribe();

        // The sender is in `live`, which this holds.
        let _ = ended.wait_for(Option::is_some).await;
        Ok(())
    }

    async fn stop(&self, spawned: &Spawned) -> Result<(), RunnerError> {
        let Some(live) = self.live(spawned) else {
            return Ok(());
        };
        let grace = self.0.options.grace;
        let mut ended = live.ended.subscribe();

        if live.is_running() {
            end_group(spawned.pid, grace).await?;
        }

        // What is left is to read its last lines, and to remove its file. An agent that ended on its own may be in the
        // middle of the end of its group.
        if timeout(grace * ENDS, ended.wait_for(Option::is_some))
            .await
            .is_err()
        {
            return Err(RunnerError::NoAnswer("the agent has not ended".to_owned()));
        }

        self.agents().remove(&key(spawned));
        Ok(())
    }

    fn ends_with_flow(&self, _: &Spawned) -> bool {
        true
    }

    // Once read, nothing of it is kept.
    async fn why_ended(&self, spawned: &Spawned) -> Option<String> {
        let mut agents = self.agents();
        let why = agents.get(&key(spawned))?.ended.borrow().clone()?;

        agents.remove(&key(spawned));
        Some(why)
    }

    // Claude keeps the conversation in the same file, whatever runs it.
    async fn read(
        &self,
        worktree: &Path,
        id: Uuid,
        reading: Reading,
    ) -> Result<ConversationPart, RunnerError> {
        transcript::read(worktree, id, reading).await
    }
}

impl Live {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_running(&self) -> bool {
        self.ended.borrow().is_none()
    }

    async fn write(&self, message: &str) -> io::Result<()> {
        let mut stdin = self.stdin.lock().await;
        let Some(stdin) = stdin.as_mut() else {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "it has ended"));
        };

        stdin.write_all(message.as_bytes()).await?;
        stdin.flush().await
    }

    /// Why it ended, with `status`: what went wrong last, and the end of what it wrote on its errors, with no secret.
    fn why(&self, status: io::Result<ExitStatus>) -> String {
        let mut state = self.state();
        let mut why = match status {
            Ok(status) => match (status.code(), status.signal()) {
                (Some(code), _) => format!("it exited with {code}"),
                (None, Some(signal)) => format!("it was ended by the signal {signal}"),
                (None, None) => "it ended".to_owned(),
            },
            Err(error) => format!("flow cannot tell how it ended: {error}"),
        };

        if let Some(failed) = state.failed.take() {
            why = format!("{why}: {failed}");
        }

        let tail = std::mem::take(&mut state.stderr).tail();

        if !tail.is_empty() {
            why = format!("{why}; it wrote: {tail}");
        }

        scrubbed(&why)
    }
}

impl Stderr {
    /// Keeps `bytes`, which come after the others.
    fn push(&mut self, bytes: &[u8]) {
        self.partial.extend_from_slice(bytes);

        while let Some(end) = self.partial.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.partial.drain(..=end).collect();
            let line = scrub(&line[..end]);

            self.size += line.len();
            self.lines.push_back(line);
        }

        // A line that does not end is scrubbed, then loses its start: its end is read again with what comes after it.
        if self.partial.len() > KEPT {
            let scrubbed = scrub(&self.partial);

            self.partial = scrubbed[scrubbed.len().saturating_sub(KEPT / 2)..].to_vec();
        }

        while self.size > KEPT
            && let Some(line) = self.lines.pop_front()
        {
            self.size -= line.len();
        }
    }

    /// Its last lines, short.
    fn tail(&self) -> String {
        let partial = scrub(&self.partial);
        let (count, longest) = TAIL;
        let lines: Vec<String> = self
            .lines
            .iter()
            .chain([&partial])
            .map(|line| String::from_utf8_lossy(line).trim().to_owned())
            .filter(|line| !line.is_empty())
            .collect();
        let last = lines[lines.len().saturating_sub(count)..].join(" / ");
        let from = last.len().saturating_sub(longest);
        let from = (from..=last.len())
            .find(|at| last.is_char_boundary(*at))
            .unwrap_or(last.len());

        last[from..].to_owned()
    }
}

/// `bytes` with no secret that the scrub of the logs knows.
fn scrub(bytes: &[u8]) -> Vec<u8> {
    let mut scrubbed = Scrubbed::new(Vec::new());

    scrubbed.write_all(bytes).expect("a Vec takes every write");
    scrubbed.into_inner()
}

/// `text` with no secret that the scrub of the logs knows.
fn scrubbed(text: &str) -> String {
    String::from_utf8_lossy(&scrub(text.as_bytes())).into_owned()
}

fn key(spawned: &Spawned) -> Key {
    (spawned.pid, spawned.started.clone())
}

fn no_answer(folder: &Path, error: &io::Error) -> RunnerError {
    RunnerError::NoAnswer(format!("{}: {error}", folder.display()))
}

/// The first prompt of `start`, once its files are checked.
async fn read_files(start: &Start<'_>) -> Result<String, RunnerError> {
    for file in start.system.into_iter().chain([start.prompt]) {
        let refused = |why: String| RunnerError::Start(format!("{}: {why}", file.display()));

        if !file.is_absolute() {
            return Err(refused("the path is not absolute".to_owned()));
        }

        let text = tokio::fs::read_to_string(file)
            .await
            .map_err(|error| refused(error.to_string()))?;

        if file != start.prompt {
            continue;
        }

        // Its program would wait for ever for a first prompt.
        if text.trim().is_empty() {
            return Err(refused("the prompt has no text".to_owned()));
        }

        return Ok(text);
    }

    unreachable!("the prompt is the last file")
}

/// Reads the output of `live` until its end, whatever it writes: a line that is too long is left out. Closing it would
/// stop the commands that its program runs in the background.
async fn read_out(stdout: ChildStdout, live: Arc<Live>) {
    let dialect = dialect::of(live.cli);

    lines(BufReader::new(stdout), |line| match dialect.read(line) {
        Event::Started { failed, key } => {
            live.init.send_replace(Some(Init { failed, key }));
        }
        Event::TurnEnded(failed) => {
            let mut state = live.state();

            state.at_rest = true;

            if failed.is_some() {
                state.failed = failed;
            }
        }
        Event::Failed(why) => live.state().failed = Some(why),
        Event::NoConversation(why) => live.state().no_conversation = Some(why),
        Event::Other => {}
    })
    .await;
}

/// Gives each line of `reader` to `each`, without its end, up to the end of `reader` or an error. A line over
/// [`LONGEST_LINE`] is left out, and is never held whole.
async fn lines(mut reader: impl AsyncBufRead + Unpin, mut each: impl FnMut(&[u8])) {
    let mut line = Vec::new();
    let mut is_too_long = false;

    loop {
        let (used, ends) = {
            let read = match reader.fill_buf().await {
                Ok([]) | Err(_) => return,
                Ok(read) => read,
            };
            let end = read.iter().position(|byte| *byte == b'\n');
            let part = &read[..end.unwrap_or(read.len())];

            if line.len() + part.len() > LONGEST_LINE {
                is_too_long = true;
                line = Vec::new();
            }

            if !is_too_long {
                line.extend_from_slice(part);
            }

            (part.len() + usize::from(end.is_some()), end.is_some())
        };

        reader.consume(used);

        if !ends {
            continue;
        }

        match std::mem::take(&mut is_too_long) {
            true => tracing::warn!("an agent wrote a line over {LONGEST_LINE} bytes, left out"),
            false => each(&line),
        }

        line.clear();
    }
}

/// Keeps the end of what `live` writes on its errors, until its end.
async fn read_err(mut stderr: ChildStderr, live: Arc<Live>) {
    let mut read = vec![0; 8192];

    let dialect = dialect::of(live.cli);

    while let Ok(count @ 1..) = stderr.read(&mut read).await {
        let mut state = live.state();

        state.stderr.push(&read[..count]);

        // Kept now: the end of the agent takes its errors for why it ended, before its start may look at them.
        if state.no_conversation.is_none() {
            let tail = state.stderr.tail();

            if dialect.has_no_conversation(&tail) {
                state.no_conversation = Some(tail);
            }
        }
    }
}

/// Waits for the end of `child`, the process of `live`, then ends what is left of its group, such as a command that it
/// left in the background, reads its last lines, and removes its file, once the group is gone. It then says why it
/// ended.
async fn wait(
    mut child: Child,
    live: Arc<Live>,
    readers: [JoinHandle<()>; 2],
    file: PathBuf,
    grace: Duration,
) {
    let status = child.wait().await;
    let conversation = &live.spawned.conversation;

    // Nothing reads it any more.
    if let Ok(mut stdin) = timeout(grace, live.stdin.lock()).await {
        stdin.take();
    }

    let ended = end_agent(&live.spawned, grace).await;

    // A process that left the group may still hold the pipes: both get one grace, together.
    let _ = timeout(grace, async {
        for reader in readers {
            let _ = reader.await;
        }
    })
    .await;

    match ended {
        Ok(()) => match tokio::fs::remove_file(&file).await {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                tracing::error!("{}: {error}", file.display());
            }
            _ => {}
        },
        // Its file stays, for the next flow to stop it.
        Err(error) => {
            tracing::error!("what the agent of {conversation} started may still run: {error}")
        }
    }

    let why = live.why(status);

    tracing::info!("the agent of {conversation} ended: {why}");
    live.ended.send_replace(Some(why));
}

/// Stops each agent that an earlier flow left in `folder`, as its file tells, and removes the file. A process with the
/// same pid that did not start at the same moment is another one, which is left alone. When the agent itself has ended,
/// as when its input closed with flow, what it started is stopped: a group keeps its id while it has a process, and the
/// system gives that id to no other process meanwhile.
///
/// The file of an agent stays while what it runs may still be there: flow then opens no run, as it would start the agent
/// again beside it. `ps` is the program that lists the processes.
///
/// # Errors
///
/// When the folder cannot be read, or what an agent runs may still be there.
async fn reap(folder: &Path, grace: Duration, ps: &str) -> Result<(), RunnerError> {
    let in_folder = |error: io::Error| no_answer(folder, &error);
    let mut entries = tokio::fs::read_dir(folder).await.map_err(in_folder)?;

    while let Some(entry) = entries.next_entry().await.map_err(in_folder)? {
        let file = entry.path();

        if file.extension().is_none_or(|extension| extension != "json") {
            continue;
        }

        let text = tokio::fs::read(&file).await.map_err(in_folder)?;

        match serde_json::from_slice::<Spawned>(&text) {
            Ok(left) => {
                let is_left = match start_time(left.pid).await {
                    Some(started) => started == left.started,
                    None => signal(left.pid, "0").await?,
                };

                let conversation = &left.conversation;
                let still_there = |error: RunnerError| {
                    RunnerError::NoAnswer(format!(
                        "the agent of {conversation} that an earlier flow left in {} may still run: {error}; stop what \
                         runs there, then start flow again: until then, it keeps {}",
                        left.worktree.display(),
                        file.display()
                    ))
                };

                if is_left {
                    tracing::info!(
                        "what the agent of {conversation} runs was left by an earlier flow: it is stopped"
                    );
                    end_group(left.pid, grace).await.map_err(still_there)?;
                }

                // Its agent may have ended long ago, and what it started still run, under another parent.
                end_marked(left.id, grace, ps).await.map_err(still_there)?;
            }
            Err(error) => tracing::warn!("{}: {error}", file.display()),
        }

        tokio::fs::remove_file(&file).await.map_err(in_folder)?;
    }

    Ok(())
}

/// Ends the group of processes `group`: asks it, then kills what is left after `grace`. A process that left the group
/// on purpose, as `setsid` and a daemon do, is out of its reach.
///
/// Once the leader of the group is waited for, the system may give its id to another process: only one that leads a new
/// group of its own, within these few seconds, would get a signal of this.
///
/// # Errors
///
/// When a process of the group is still there, or `kill` does not run.
async fn end_group(group: u32, grace: Duration) -> Result<(), RunnerError> {
    if !signal(group, "TERM").await? || is_gone(group, grace).await? {
        return Ok(());
    }

    signal(group, "KILL").await?;

    match is_gone(group, grace).await? {
        true => Ok(()),
        false => Err(RunnerError::NoAnswer(format!(
            "the processes of the group {group} have not ended"
        ))),
    }
}

/// Ends the group of the agent `spawned`, and every process marked with its conversation, together: each gets the same
/// grace.
///
/// # Errors
///
/// When a process is still there, or `kill` or `ps` does not run.
async fn end_agent(spawned: &Spawned, grace: Duration) -> Result<(), RunnerError> {
    let (group, marked) = tokio::join!(
        end_group(spawned.pid, grace),
        end_marked(spawned.id, grace, "ps")
    );

    group.and(marked)
}

/// Ends each process marked with the conversation `id`, as [`end_group`] ends a group: asks them, then kills what is
/// left after `grace`. `ps` lists the processes.
///
/// # Errors
///
/// When a process is still there, or `kill` or `ps` does not run.
async fn end_marked(id: Uuid, grace: Duration, ps: &str) -> Result<(), RunnerError> {
    let mut left = Vec::new();

    for signal in ["TERM", "KILL"] {
        left = marked(id, ps).await?.iter().map(u32::to_string).collect();

        if left.is_empty() {
            return Ok(());
        }

        // One that ended meanwhile is no error: what is left is looked at again.
        send_with("kill", &left, signal).await?;

        let until = Instant::now() + grace;

        while Instant::now() < until {
            if marked(id, ps).await?.is_empty() {
                return Ok(());
            }

            tokio::time::sleep(LOOK).await;
        }
    }

    Err(RunnerError::NoAnswer(format!(
        "the processes {} have not ended",
        left.join(", ")
    )))
}

/// The processes that run with the mark of the conversation `id`. A process that has ended and is not waited for yet
/// has no environment: it is not one.
///
/// # Errors
///
/// When `ps`, the program that lists them, does not run, or cannot show the environment.
async fn marked(id: Uuid, ps: &str) -> Result<Vec<u32>, RunnerError> {
    // `e` shows the environment after the command, of the processes of this user, with `ps` of Linux and of macOS.
    let output = Command::new(ps)
        .args(["axeww", "-o", "pid=,command="])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await
        .map_err(|error| RunnerError::NoAnswer(format!("{ps} did not run: {error}")))?;

    if !output.status.success() {
        return Err(RunnerError::NoAnswer(format!(
            "{ps} cannot show the processes: it {}",
            output.status
        )));
    }

    Ok(marked_in(&String::from_utf8_lossy(&output.stdout), id))
}

/// The pids of the lines of `ps` whose words hold the mark of `id`.
fn marked_in(listed: &str, id: Uuid) -> Vec<u32> {
    let mark = format!("{MARK}={id}");

    listed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_ascii_whitespace();
            let pid = words.next()?.parse().ok()?;

            words.any(|word| word == mark).then_some(pid)
        })
        .collect()
}

/// Whether the group `group` has no process within `limit`.
async fn is_gone(group: u32, limit: Duration) -> Result<bool, RunnerError> {
    let until = Instant::now() + limit;

    loop {
        if !signal(group, "0").await? {
            return Ok(true);
        }

        if Instant::now() >= until {
            return Ok(false);
        }

        tokio::time::sleep(LOOK).await;
    }
}

/// Sends `signal` to each process of the group `group`, and whether one got it.
///
/// # Errors
///
/// When `kill` does not run: it cannot tell.
async fn signal(group: u32, signal: &str) -> Result<bool, RunnerError> {
    send_with("kill", &[format!("-{group}")], signal).await
}

/// Sends `signal` with the program `kill` to `targets`, a pid each or, after `-`, a group, and whether all got it.
async fn send_with(kill: &str, targets: &[String], signal: &str) -> Result<bool, RunnerError> {
    let sent = Command::new(kill)
        .args(["-s", signal, "--"])
        .args(targets)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
    let sent =
        sent.map_err(|error| RunnerError::NoAnswer(format!("{kill} did not run: {error}")))?;

    // It says so when no process has the group.
    Ok(sent.success())
}

/// When the process `pid` started, or `None` when there is none.
async fn start_time(pid: u32) -> Option<String> {
    let output = Command::new("ps")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    let started = String::from_utf8_lossy(&output.stdout).trim().to_owned();

    (output.status.success() && !started.is_empty()).then_some(started)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_line_too_long_is_left_out() {
        let long = vec![b'x'; LONGEST_LINE + 1];
        let text = [&b"one\n"[..], &long, b"\ntwo\nthree"].concat();
        let mut read = Vec::new();

        lines(BufReader::with_capacity(1024, &text[..]), |line| {
            read.push(String::from_utf8_lossy(line).into_owned());
        })
        .await;

        // The last one has no end: its program ended in the middle of it.
        assert_eq!(read, ["one", "two"]);
    }

    #[test]
    fn the_tail_is_short() {
        let mut stderr = Stderr::default();

        stderr.push(
            (1..=9)
                .map(|n| format!("line {n}\n"))
                .collect::<String>()
                .as_bytes(),
        );
        assert_eq!(stderr.tail(), "line 5 / line 6 / line 7 / line 8 / line 9");

        let mut stderr = Stderr::default();

        stderr.push("é".repeat(800).as_bytes());
        assert_eq!(stderr.tail().len(), 1000);
    }

    #[test]
    fn a_secret_is_scrubbed_before_any_cut() {
        let token = "t".repeat(1200);
        let mut stderr = Stderr::default();

        // In two parts, the token alone in the second one.
        stderr.push(b"the API said: Bearer ");
        stderr.push(format!("{token}\n").as_bytes());
        assert_eq!(stderr.tail(), "the API said: Bearer REDACTED");

        // Over the end of what is kept, in a line that does not end.
        let mut stderr = Stderr::default();

        stderr.push(&vec![b'x'; KEPT - 10]);
        stderr.push(format!(" Bearer {token}").as_bytes());
        stderr.push(&vec![b'y'; KEPT]);

        let tail = stderr.tail();

        assert!(!tail.contains("ttt"), "{tail}");
    }

    #[tokio::test]
    async fn a_kill_that_does_not_run_is_an_error() {
        let sent = send_with("no-such-kill-for-flow", &["-1".to_owned()], "0").await;

        assert!(
            matches!(&sent, Err(RunnerError::NoAnswer(why)) if why.contains("did not run")),
            "{sent:?}"
        );
        // No process has this group.
        assert_eq!(signal(u32::MAX >> 2, "0").await, Ok(false));
    }

    #[tokio::test]
    async fn a_reap_that_cannot_look_keeps_the_file_and_fails() {
        let folder = tempfile::tempdir().expect("a folder");
        // Its process is gone, and what it started cannot be looked for.
        let left = Spawned {
            id: Uuid::new_v4(),
            pid: u32::MAX >> 2,
            started: "Thu Jan  1 00:00:00 1970".to_owned(),
            conversation: "1-write".to_owned(),
            worktree: PathBuf::from("/nowhere/flow-12"),
        };
        let file = folder.path().join(format!("{}.json", left.id));

        std::fs::write(&file, serde_json::to_vec(&left).expect("JSON")).expect("it writes");

        let reaped = reap(
            folder.path(),
            Duration::from_millis(100),
            "no-such-ps-for-flow",
        )
        .await;

        assert!(
            matches!(&reaped, Err(RunnerError::NoAnswer(why)) if why.contains("the agent of 1-write that an earlier flow left in /nowhere/flow-12 may still run: no-such-ps-for-flow did not run")),
            "{reaped:?}"
        );
        assert!(file.exists());
        // Once it can look, the file goes.
        reap(folder.path(), Duration::from_millis(100), "ps")
            .await
            .expect("it is reaped");
        assert!(!file.exists());
    }

    #[test]
    fn a_process_is_marked_by_a_word_of_its_environment() {
        let id = Uuid::new_v4();
        let listed = format!(
            "  12 sleep 120 HOME=/home/x {MARK}={id} PATH=/bin\n  13 sleep 120 {MARK}={id}0\n  14 echo {MARK}={id}\nnot a line\n"
        );

        // The word alone: not one that starts with it.
        assert_eq!(marked_in(&listed, id), [12, 14]);
        assert_eq!(marked_in(&listed, Uuid::new_v4()), Vec::<u32>::new());
    }
}
