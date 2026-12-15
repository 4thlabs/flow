//! A run: a workflow that goes from its first state to its end, on one subject, with its agents.

mod git;

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use flow_api::{Outcome, Report};
use serde::{Deserialize, Serialize};

use crate::check::{Refused, check};
use crate::journal::{Entry, Journal, What};
use crate::runner::{Runner, RunnerError, Start};
use crate::workflow::{EvalError, Facts, Loaded, State};

/// The file of what flow needs to go on after it stopped. No guard sees it.
const KEPT: &str = "run.json";

/// A run, kept in a folder of its own: its journal, its prompts, and what its agents write out of the worktree.
///
/// A method that is dropped before its end may leave an agent that flow does not know: let each one end.
#[derive(Debug)]
pub struct Run<R: Runner> {
    runner: R,
    loaded: Loaded,
    folder: PathBuf,
    journal: Arc<Mutex<Journal>>,
    kept: Kept<R::Session>,
}

/// What a run works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opening {
    /// The repository, as the forge names it, such as `4thlabs/flow`.
    pub repo: String,
    /// What the run works on, such as the number of an issue.
    pub subject: String,
    /// The folder where the agents work: a worktree made for the run, on its branch.
    pub worktree: PathBuf,
    /// The language of the maintainer.
    pub language: String,
}

/// Where a run is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// An agent is at work on the task of the state.
    Working,
    /// The agent waits for the answer of the maintainer. Its questions are in the last report.
    Asking,
    /// Nothing goes on until the maintainer restarts the task, or stops the run.
    Paused {
        /// What happened.
        why: String,
    },
    /// The run came to the end of its workflow.
    Ended,
    /// The maintainer stopped the run.
    Stopped,
}

/// Why a run did not do what it was asked.
#[derive(Debug)]
pub enum RunError {
    /// The run is not at a point where it can be done.
    NotNow(String),
    /// The report is wrong, and the agent must mend it.
    Report(Refused),
    /// The runner failed.
    Runner(RunnerError),
    /// An expression of the workflow has no value.
    Value(EvalError),
    /// Git does not tell the state of the worktree.
    Git(String),
    /// A file of the run cannot be read or written.
    File(PathBuf, io::Error),
}

/// What flow needs to go on after it stopped.
#[derive(Debug, Serialize, Deserialize)]
struct Kept<S> {
    opening: Opening,
    state: String,
    /// The `n` of the last report that the run acted on.
    seen: i64,
    status: Status,
    /// The agent at work, and those that keep their conversation, by name.
    sessions: BTreeMap<String, S>,
}

impl<R: Runner> Run<R> {
    /// Starts a run of `loaded` in `folder`, which is created, up to the start of its first agent. When that one does
    /// not start, the run is there, and is paused.
    ///
    /// # Errors
    ///
    /// When `folder` has a run already, the worktree has no branch, or a file cannot be written.
    pub async fn start(
        runner: R,
        loaded: Loaded,
        folder: PathBuf,
        opening: Opening,
    ) -> Result<Self, RunError> {
        let file = folder.join(KEPT);

        if tokio::fs::try_exists(&file).await.map_err(in_file(&file))? {
            return Err(RunError::NotNow(format!(
                "{} has a run already",
                folder.display()
            )));
        }

        git::branch(&opening.worktree).await?;
        tokio::fs::create_dir_all(&folder)
            .await
            .map_err(in_file(&folder))?;

        let kept = Kept {
            opening,
            state: loaded.workflow.first.clone(),
            seen: 0,
            status: Status::Working,
            sessions: BTreeMap::new(),
        };
        let mut run = Self {
            runner,
            loaded,
            journal: open_journal(&folder).await?,
            folder,
            kept,
        };

        run.enter().await?;
        Ok(run)
    }

    /// Opens the run kept in `folder`, after flow stopped. [`Run::advance`] then acts on a report that flow had no time
    /// to act on, and [`Run::look`] sees whether its agent is still there.
    ///
    /// # Errors
    ///
    /// When a file of the run cannot be read, or `loaded` no longer has the state of the run.
    pub async fn open(runner: R, loaded: Loaded, folder: PathBuf) -> Result<Self, RunError> {
        let file = folder.join(KEPT);
        let text = tokio::fs::read(&file).await.map_err(in_file(&file))?;
        let kept: Kept<R::Session> =
            serde_json::from_slice(&text).map_err(|error| in_file(&file)(error.into()))?;

        if !loaded.workflow.states.contains_key(&kept.state) {
            let state = &kept.state;

            return Err(RunError::NotNow(format!(
                "the workflow no longer has the state {state:?}, where the run is"
            )));
        }

        Ok(Self {
            runner,
            loaded,
            journal: open_journal(&folder).await?,
            folder,
            kept,
        })
    }

    /// Where the run is.
    pub fn status(&self) -> &Status {
        &self.kept.status
    }

    /// The name of its state.
    pub fn state(&self) -> &str {
        &self.kept.state
    }

    /// What it works on.
    pub fn opening(&self) -> &Opening {
        &self.kept.opening
    }

    /// Every entry of its journal, in order.
    pub fn entries(&self) -> Vec<Entry> {
        self.journal().entries().to_vec()
    }

    /// Takes the report of the agent at work. The run does not act on it yet: [`Run::advance`] does, once the agent has
    /// its answer, as it may stop that agent.
    ///
    /// # Errors
    ///
    /// [`RunError::Report`] when the report is wrong: the agent mends it and gives it again.
    pub async fn report(&mut self, report: Report) -> Result<(), RunError> {
        self.refuse_unless_working("no task waits for a report")?;

        let (task, agent) = self.task()?;
        let head = git::head(&self.kept.opening.worktree).await?;

        check(&report, &task, &head, self.journal().entries()).map_err(RunError::Report)?;
        self.push(agent, What::Report { report }).await
    }

    /// Acts on the last report, when it was not done yet: goes to the next state and starts its task, or waits for the
    /// maintainer. What fails on the way pauses the run.
    ///
    /// # Errors
    ///
    /// When a file of the run cannot be written.
    pub async fn advance(&mut self) -> Result<(), RunError> {
        let Some((n, outcome, summary)) = self.unseen() else {
            return Ok(());
        };

        self.kept.seen = n;

        match outcome {
            Outcome::NeedsDecision => self.set(Status::Asking).await,
            Outcome::Failed => self.pause(summary).await,
            Outcome::Done | Outcome::NothingToDo => self.leave().await,
        }
    }

    /// Gives the words of the maintainer to the agent: the answer to its question, or a message while it works.
    ///
    /// # Errors
    ///
    /// When no agent is there to read them, or they did not reach it. They are then not in the journal.
    pub async fn say(&mut self, words: &str) -> Result<(), RunError> {
        let (_, agent) = self.task()?;
        let is_answer = self.kept.status == Status::Asking;

        if !is_answer {
            self.refuse_unless_working("no agent is there to read it")?;
        }

        let Some(session) = self.kept.sessions.get(&agent) else {
            return Err(RunError::NotNow("its agent is not there".to_owned()));
        };

        self.runner
            .send(session, words)
            .await
            .map_err(RunError::Runner)?;

        let words = words.to_owned();
        let what = match is_answer {
            true => What::Answer {
                answers: agent,
                words,
            },
            false => What::Message { to: agent, words },
        };

        self.push(crate::journal::MAINTAINER.to_owned(), what)
            .await?;
        self.set(Status::Working).await
    }

    /// Sees whether the agent is still there, and pauses the run when it is not.
    ///
    /// # Errors
    ///
    /// When the runner cannot say, or a file of the run cannot be written.
    pub async fn look(&mut self) -> Result<(), RunError> {
        let waits = matches!(self.kept.status, Status::Working | Status::Asking);

        if !waits || self.unseen().is_some() {
            return Ok(());
        }

        let (task, agent) = self.task()?;

        if self.is_there(&agent).await? {
            return Ok(());
        }

        self.kept.sessions.remove(&agent);
        self.pause(format!("the agent of {task} ended with no report"))
            .await
    }

    /// Starts the task of a paused run again, with a new conversation of its agent.
    ///
    /// # Errors
    ///
    /// When the run is not paused, or its agent is still there and cannot be stopped.
    pub async fn restart(&mut self) -> Result<(), RunError> {
        if !matches!(self.kept.status, Status::Paused { .. }) {
            return Err(self.not_now("only a paused run is restarted"));
        }

        let (_, agent) = self.task()?;

        self.dismiss(&agent).await?;
        self.enter().await
    }

    /// Stops the run and its agents. Its branch, its worktree and its folder stay.
    ///
    /// # Errors
    ///
    /// When the run is over, or an agent cannot be stopped: the run is then as it was.
    pub async fn stop(&mut self) -> Result<(), RunError> {
        if matches!(self.kept.status, Status::Ended | Status::Stopped) {
            return Err(self.not_now("it is over"));
        }

        self.dismiss_all().await?;
        self.set(Status::Stopped).await
    }

    /// Goes from the state whose task is over to the next one.
    async fn leave(&mut self) -> Result<(), RunError> {
        let (_, agent) = self.task()?;
        let next = {
            let workflow = &self.loaded.workflow;
            let next = workflow.next(self.current(), self.journal().entries());

            next.map(|next| next.map(|transition| transition.to.clone()))
        };

        match next {
            Ok(Some(to)) => self.kept.state = to,
            Ok(None) => {}
            Err(error) => return self.pause(error.to_string()).await,
        }

        if !self.loaded.workflow.agents[&agent].keep
            && let Err(error) = self.dismiss(&agent).await
        {
            return self
                .pause(format!("{agent} cannot be stopped: {error}"))
                .await;
        }

        self.enter().await
    }

    /// Starts the task of the state, or ends the run when the state has none.
    async fn enter(&mut self) -> Result<(), RunError> {
        if self.current().task.is_none() {
            self.set(Status::Ended).await?;

            return self.dismiss_all().await;
        }

        // What the run is when flow stops before the end of the start.
        let why = "flow stopped while the task started: its agent may be there, unknown to flow";

        self.pause(why.to_owned()).await?;

        match self.begin().await {
            Ok(()) => self.set(Status::Working).await,
            Err(error) => self.pause(error.to_string()).await,
        }
    }

    /// Gives the task of the state to its agent: to the one that kept its conversation, or to a new one.
    async fn begin(&mut self) -> Result<(), RunError> {
        let (task, agent) = self.task()?;
        let name = format!("{}-{task}", self.journal().entries().len() + 1);
        let scratch = self.folder.join("scratch").join(&name);
        let prompt = self.folder.join("prompts").join(format!("{name}.md"));
        let text = self.fill(&task, &scratch).await?;

        tokio::fs::create_dir_all(&scratch)
            .await
            .map_err(in_file(&scratch))?;
        write(&prompt, &text).await?;

        if self.is_there(&agent).await? {
            let sent = self.runner.send(&self.kept.sessions[&agent], &text).await;

            return sent.map_err(RunError::Runner);
        }

        let system = &self.loaded.systems[&agent];
        let file = self.folder.join("systems").join(format!("{agent}.md"));

        write(&file, system).await?;

        let opening = &self.kept.opening;
        let start = Start {
            title: &format!("{} #{} {task}", opening.repo, opening.subject),
            worktree: &opening.worktree,
            agent: &self.loaded.workflow.agents[&agent],
            system: (!system.is_empty()).then_some(file.as_path()),
            prompt: &prompt,
        };
        let session = self.runner.start(start).await.map_err(RunError::Runner)?;

        self.kept.sessions.insert(agent, session);
        Ok(())
    }

    /// The prompt of `task`, filled.
    async fn fill(&self, task: &str, scratch: &Path) -> Result<String, RunError> {
        let opening = &self.kept.opening;
        let facts = Facts {
            repo: opening.repo.clone(),
            subject: opening.subject.clone(),
            worktree: opening.worktree.display().to_string(),
            branch: git::branch(&opening.worktree).await?,
            head: git::head(&opening.worktree).await?,
            scratch: scratch.display().to_string(),
            language: opening.language.clone(),
        };
        let prompt = &self.loaded.prompts[task];

        prompt
            .fill(&self.loaded.workflow, self.journal().entries(), &facts)
            .map_err(RunError::Value)
    }

    /// Whether `agent` has a conversation that still runs.
    async fn is_there(&self, agent: &str) -> Result<bool, RunError> {
        match self.kept.sessions.get(agent) {
            Some(session) => self
                .runner
                .is_running(session)
                .await
                .map_err(RunError::Runner),
            None => Ok(false),
        }
    }

    /// Stops `agent`, when it has a conversation.
    async fn dismiss(&mut self, agent: &str) -> Result<(), RunError> {
        if let Some(session) = self.kept.sessions.get(agent) {
            self.runner.stop(session).await.map_err(RunError::Runner)?;
            self.kept.sessions.remove(agent);
        }

        Ok(())
    }

    async fn dismiss_all(&mut self) -> Result<(), RunError> {
        let agents: Vec<String> = self.kept.sessions.keys().cloned().collect();

        for agent in agents {
            self.dismiss(&agent).await?;
        }

        self.save().await
    }

    /// The last report, when the run did not act on it yet: its `n`, its outcome and its summary.
    fn unseen(&self) -> Option<(i64, Outcome, String)> {
        let journal = self.journal();
        let mut last = journal.entries().iter().rev();

        last.by_ref()
            .take_while(|entry| entry.n > self.kept.seen)
            .find_map(|entry| match &entry.what {
                What::Report { report } => Some((entry.n, report.outcome, report.summary.clone())),
                _ => None,
            })
    }

    fn current(&self) -> &State {
        &self.loaded.workflow.states[&self.kept.state]
    }

    /// The task of the state, and the name of its agent.
    fn task(&self) -> Result<(String, String), RunError> {
        let Some(task) = &self.current().task else {
            return Err(self.not_now("it is over"));
        };

        Ok((task.clone(), self.loaded.workflow.tasks[task].agent.clone()))
    }

    fn refuse_unless_working(&self, why: &str) -> Result<(), RunError> {
        match self.kept.status == Status::Working && self.unseen().is_none() {
            true => Ok(()),
            false => Err(self.not_now(why)),
        }
    }

    fn not_now(&self, why: &str) -> RunError {
        RunError::NotNow(format!("the run is {}: {why}", self.kept.status))
    }

    async fn pause(&mut self, why: String) -> Result<(), RunError> {
        self.set(Status::Paused { why }).await
    }

    async fn set(&mut self, status: Status) -> Result<(), RunError> {
        self.kept.status = status;
        self.save().await
    }

    /// Writes what is kept, whole or not at all.
    async fn save(&self) -> Result<(), RunError> {
        let file = self.folder.join(KEPT);
        let new = self.folder.join("run.json.new");
        let text =
            serde_json::to_vec_pretty(&self.kept).map_err(|error| in_file(&file)(error.into()))?;

        tokio::fs::write(&new, text).await.map_err(in_file(&new))?;
        tokio::fs::rename(&new, &file).await.map_err(in_file(&file))
    }

    async fn push(&self, from: String, what: What) -> Result<(), RunError> {
        let journal = Arc::clone(&self.journal);
        let pushed = blocking(move || lock(&journal).push(from, what).map(drop)).await;

        pushed.map_err(in_file(&self.folder))
    }

    fn journal(&self) -> MutexGuard<'_, Journal> {
        lock(&self.journal)
    }
}

async fn open_journal(folder: &Path) -> Result<Arc<Mutex<Journal>>, RunError> {
    let file = folder.join("journal.jsonl");
    let path = file.clone();
    let journal = blocking(move || Journal::open(&path)).await;

    Ok(Arc::new(Mutex::new(journal.map_err(in_file(&file))?)))
}

/// Writes `text` in `file`, with its folder.
async fn write(file: &Path, text: &str) -> Result<(), RunError> {
    if let Some(folder) = file.parent() {
        tokio::fs::create_dir_all(folder)
            .await
            .map_err(in_file(folder))?;
    }

    tokio::fs::write(file, text).await.map_err(in_file(file))
}

/// The result of `work`, which blocks on the disk.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(work).await?
}

fn lock(journal: &Mutex<Journal>) -> MutexGuard<'_, Journal> {
    journal.lock().expect("nothing panics with the journal")
}

/// Names the file of an error.
fn in_file(file: &Path) -> impl Fn(io::Error) -> RunError {
    let file = file.to_owned();

    move |error| RunError::File(file.clone(), error)
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Working => f.write_str("at work"),
            Self::Asking => f.write_str("waiting for an answer"),
            Self::Paused { why } => write!(f, "paused ({why})"),
            Self::Ended => f.write_str("ended"),
            Self::Stopped => f.write_str("stopped"),
        }
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotNow(why) | Self::Git(why) => f.write_str(why),
            Self::Report(refused) => refused.fmt(f),
            Self::Runner(error) => error.fmt(f),
            Self::Value(error) => error.fmt(f),
            Self::File(file, error) => write!(f, "{}: {error}", file.display()),
        }
    }
}

impl Error for RunError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NotNow(_) | Self::Git(_) => None,
            Self::Report(refused) => Some(refused),
            Self::Runner(error) => Some(error),
            Self::Value(error) => Some(error),
            Self::File(_, error) => Some(error),
        }
    }
}
