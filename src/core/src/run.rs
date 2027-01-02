//! A run: a workflow that goes from its first state to its end, on one subject, with its agents.

mod publish;

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Instant, SystemTime};

pub use flow_api::Status;
use flow_api::{Change, Conversation, NewRun, Outcome, Report, RunDetail};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch};
use uuid::Uuid;

use crate::check::{CheckError, Checked, Refused, check};
use crate::forge::{Forge, Forges};
use crate::git::{self, GitError};
use crate::journal::{Entry, Journal, What, asked, moment, read_moment};
use crate::news::News;
use crate::runner::{Host, Runner, RunnerError, Start};
use crate::source_control::{SourceControl, SourceError};
use crate::subject::{Brief, Subject, Title};
use crate::turns::{Turn, Turns};
use crate::workflow::{self, EvalError, Facts, Given, LoadError, Loaded, State, Workflow};
use publish::Publishing;

/// The file of what flow needs to go on after it stopped. No guard sees it.
pub(crate) const KEPT: &str = "run.json";

/// A run, kept in a folder of its own: its journal, its prompts, and what its agents write out of the worktree.
///
/// A method that is dropped before its end may leave an agent that flow does not know: let each one end.
#[derive(Debug)]
pub struct Run<H: Host, S, F = Forges> {
    runner: Runner<H>,
    /// What makes its worktree, and shares its work.
    source: S,
    /// What does the tasks with no agent.
    publishing: Publishing<F>,
    /// The folder of the workflows, to read the one of the run again.
    workflows: PathBuf,
    /// Its workflow, or why there is none, as its files are gone or wrong: a run that is over and a ticket may have none.
    /// It is read again before the run goes on.
    loaded: Result<Loaded, String>,
    folder: PathBuf,
    journal: Arc<Mutex<Journal>>,
    kept: Kept<H::Session>,
    at_work: watch::Sender<Option<H::Session>>,
    /// How many times the agent at work was asked for its report.
    reminders: u32,
    /// How many more times to look whether the agent at work ended its turn while flow was not there to take it.
    looks: u32,
    /// The moment just before [`Run::look`] asked the agent at work for its report.
    asked: Option<Instant>,
    turns: Turns,
    /// Where to tell that the run changed: [`crate::Runs`] sets it for the runs of its list.
    told: Option<Told>,
    /// How its file holds it while a start or an answer is under way, as [`Run::hold_in_file`] says.
    holding: Option<Holding>,
    /// The words of the user that it sends to an agent, trimmed, from before the send until its journal holds them, as
    /// [`crate::Runs`] reads them to tell the user's words in a conversation. Words that the journal could not take stay:
    /// they reached the agent.
    saying: Arc<Mutex<Vec<String>>>,
}

/// How the file of a run holds it while a start or an answer is under way.
#[derive(Debug)]
struct Holding {
    /// Why it is paused there.
    why: String,
    /// Whether its task is given there.
    given: bool,
}

/// Where a run of [`crate::Runs`] tells that it changed, under its name there, and its view and its conversations,
/// which the list reads without the lock of the run.
#[derive(Debug)]
struct Told {
    changes: broadcast::Sender<Change>,
    name: String,
    view: Arc<Mutex<Shown>>,
    talks: Arc<Mutex<Talks>>,
}

/// What a run shows of the conversations of its agents, which [`crate::Runs`] reads without the lock of the run.
#[derive(Debug, Clone, Default)]
pub(crate) struct Talks {
    /// Each conversation that it began, in order, as [`Run::conversations`] gives them, with the worktree where the
    /// program of its agent keeps it: the run may have forgotten it since, and the file is still there.
    pub(crate) conversations: Vec<(Conversation, Option<PathBuf>)>,
}

/// What [`crate::Runs`] reads of a run without its lock.
#[derive(Debug)]
pub(crate) struct Shown {
    pub(crate) detail: RunDetail,
    /// When it was put in the queue.
    pub(crate) queued: SystemTime,
    /// The run as it was given, while it is a ticket, as [`Run::is_ticket`] says.
    pub(crate) ticket: Option<NewRun>,
    /// Why it has no workflow: a ticket does not start then.
    pub(crate) problem: Option<String>,
}

/// What a change makes of a ticket, checked and not written yet, as [`Run::prepare`] gives it.
#[derive(Debug)]
pub(crate) struct Prepared {
    opening: Opening,
    loaded: Loaded,
    state: String,
}

/// What a run works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Stored")]
pub struct Opening {
    /// The name of its workflow: a folder, among those of the workflows.
    pub workflow: String,
    /// The repository, as the forge names it, such as `4thlabs/flow`.
    pub repo: String,
    /// Its short name, such as `#12`.
    pub subject: Subject,
    /// What it is called in the lists, such as the title of its issue, when who started it gave one. A file of a run
    /// that has none leaves it out, as one written before titles does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<Title>,
    /// What the maintainer asks.
    pub brief: Brief,
    /// The folder where the agents work: a worktree for this run, on its branch. Else flow makes one, and removes it at
    /// the end.
    pub worktree: Option<PathBuf>,
    /// The language of the maintainer.
    pub language: String,
}

/// An [`Opening`] as its file holds it, which flow wrote. Its subject and its title are not checked again: `runs_start`
/// checks new ones, and one written before the brief, which has none, was the number of an issue of its repository,
/// which was all that it asked, and nothing checked it. One written before titles has none. A run must open as it was,
/// or flow would not start while it is not over.
#[derive(Deserialize)]
struct Stored {
    workflow: String,
    repo: String,
    subject: String,
    #[serde(default)]
    title: Option<String>,
    brief: Option<Brief>,
    worktree: Option<PathBuf>,
    language: String,
}

impl From<Stored> for Opening {
    fn from(stored: Stored) -> Self {
        let Stored {
            workflow,
            repo,
            subject,
            title,
            brief,
            worktree,
            language,
        } = stored;

        // A prompt that reads `#{{run.subject}}` still gives `#12` for it.
        let brief = brief.unwrap_or_else(|| {
            format!("#{subject}")
                .parse()
                .expect("`#` alone is not empty")
        });
        let subject = Subject::unchecked(&subject);

        Self {
            workflow,
            repo,
            subject,
            title: title.as_deref().map(Title::unchecked),
            brief,
            worktree,
            language,
        }
    }
}

impl From<&Opening> for NewRun {
    fn from(opening: &Opening) -> Self {
        Self {
            workflow: opening.workflow.clone(),
            repo: opening.repo.clone(),
            subject: opening.subject.to_string(),
            title: opening.title.as_ref().map(ToString::to_string),
            brief: opening.brief.to_string(),
            worktree: opening
                .worktree
                .as_ref()
                .map(|path| path.display().to_string()),
        }
    }
}

/// Why a run did not do what it was asked.
#[derive(Debug)]
pub enum RunError {
    /// The run is not at a point where it can be done.
    NotNow(String),
    /// The report is wrong, and the agent must mend it.
    Report(Refused),
    /// The files of the workflow are wrong.
    Workflow(LoadError),
    /// Runs that are not over cannot be opened.
    Broken(Vec<(String, RunError)>),
    /// The runner failed.
    Runner(RunnerError),
    /// The source control did not make the worktree.
    Source(SourceError),
    /// These agents cannot be stopped, and may still run.
    Stop(Vec<(String, RunnerError)>),
    /// An expression of the workflow has no value.
    Value(EvalError),
    /// Git does not tell the state of the worktree.
    Git(String),
    /// A file of the run cannot be read or written.
    File(PathBuf, io::Error),
    /// The run began no conversation under this id.
    NoConversation(String),
}

/// How many times flow asks an agent for the report of one task. More than once, as a message may reach it just after it
/// ended its turn.
const REMINDERS: u32 = 2;

/// How many times flow looks whether an agent ended its turn while flow was not there. More than once, as the runner may
/// take an agent that has just ended its turn for one at work.
const LOOKS: u32 = 2;

/// What flow needs to go on after it stopped.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept<S> {
    opening: Opening,
    /// The folder where the agents work, once it is there.
    worktree: Option<PathBuf>,
    state: String,
    /// The `n` of the last report that the run acted on.
    seen: i64,
    status: Status,
    /// Since when it is in its status. A launch from the queue writes no entry in the journal, which cannot tell it. A
    /// run kept before flow kept it has none, until [`Run::open`] takes it from the journal.
    #[serde(default)]
    since: Option<SystemTime>,
    /// When it was put in the queue.
    queued: SystemTime,
    /// Whether it was launched, were it in the queue again since. A run kept before flow kept it has none, until
    /// [`Run::open`] tells it from its status and its journal.
    #[serde(default)]
    started: Option<bool>,
    /// Whether the agent of the task has got it.
    given: bool,
    /// The agent at work, and those that keep their conversation, by name.
    sessions: BTreeMap<String, Talk<S>>,
    /// The id of the conversation of each agent that keeps it, by name, under which its program keeps it on the disk. It
    /// stays when the process of the agent ends, so that a new one goes on with it. A run kept before flow gave ids has
    /// none.
    #[serde(default)]
    conversations: BTreeMap<String, Uuid>,
    /// Each conversation that the run began, in order, of every agent, stateless or not: `conversations` holds the
    /// kept agents only, and a new conversation replaces a lost one there. A run kept before flow kept them has none.
    #[serde(default)]
    began: Vec<Began>,
    /// The start under way, until the runner says how it went. One that a stop of flow cut, or that gave no answer, may
    /// have left an agent that flow does not know: it is found and stopped before any other start or stop.
    #[serde(default)]
    starting: Option<Starting>,
    /// The names of the earlier runs of its repository and subject, oldest first, as the prompts read them:
    /// [`crate::Runs`] finds them when the run starts for the first time. A run kept before flow gave them has none.
    #[serde(default)]
    earlier: Vec<String>,
    /// The link of the pull request that flow opened at the state, or found open there.
    #[serde(default)]
    link: Option<String>,
}

impl<S> Kept<S> {
    /// Puts the run in `status`, since now when it was in another one.
    fn put(&mut self, status: Status) {
        if self.status != status {
            self.status = status;
            self.since = Some(SystemTime::now());
        }
    }

    /// As [`Run::is_ticket`].
    fn is_ticket(&self) -> bool {
        self.status == Status::Queued && self.started == Some(false)
    }

    /// The state where a ticket begins: the first one of `workflow`, its workflow as its files are now, or the one where
    /// the user sent it, when it `was_sent`, as its journal then tells.
    fn begins_at<'a>(&'a self, was_sent: bool, workflow: &'a Workflow) -> &'a str {
        match was_sent {
            true => &self.state,
            false => &workflow.first,
        }
    }
}

/// A conversation that a run began.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Began {
    agent: String,
    /// The id under which the program of the agent keeps it.
    id: Uuid,
    /// When its agent started.
    at: SystemTime,
    /// The real path of the worktree of its agent, by which its program finds it, or its path as flow had it when it
    /// had none.
    worktree: PathBuf,
}

/// A start of an agent, under way.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Starting {
    agent: String,
    /// The name of the conversation, by which the runner finds the agent.
    conversation: String,
}

/// The last report, which the run did not act on yet.
#[derive(Debug)]
struct Unseen {
    n: i64,
    outcome: Outcome,
    summary: String,
    /// Whether it answers the question of an agent.
    is_answer: bool,
}

/// A conversation with an agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Talk<S> {
    /// Its name, which no other one of the run has. Each process of an agent has its own, as the end of its turns and
    /// its reports are those of that process.
    name: String,
    session: S,
}

impl<H: Host, S: SourceControl> Run<H, S> {
    /// [`Run::create_with`], with the forges that flow knows, and the token of none.
    ///
    /// # Errors
    ///
    /// As [`Run::create_with`].
    pub async fn create(
        runner: Runner<H>,
        source: S,
        workflows: &Path,
        folder: PathBuf,
        opening: Opening,
    ) -> Result<Self, RunError> {
        let forges = Forges::default();

        Self::create_with(runner, source, forges, workflows, folder, opening).await
    }

    /// [`Run::open_with`], with the forges that flow knows, and the token of none.
    ///
    /// # Errors
    ///
    /// As [`Run::open_with`].
    pub async fn open(
        runner: Runner<H>,
        source: S,
        workflows: &Path,
        folder: PathBuf,
    ) -> Result<Self, RunError> {
        Self::open_with(runner, source, Forges::default(), workflows, folder).await
    }
}

impl<H: Host, S: SourceControl, F: Forge> Run<H, S, F> {
    /// Makes a run in `folder`, which is created, with one of the workflows of the folder `workflows`. It is in the queue
    /// until [`Run::launch`]. `source` makes its worktree, and does its tasks with no agent, with `forge`.
    ///
    /// # Errors
    ///
    /// When the workflow is wrong, `folder` has a run already, the worktree has no branch, or a file cannot be written.
    pub async fn create_with(
        runner: Runner<H>,
        source: S,
        forge: F,
        workflows: &Path,
        folder: PathBuf,
        opening: Opening,
    ) -> Result<Self, RunError> {
        let (folder, workflows) = (absolute(&folder)?, absolute(workflows)?);
        let loaded = load(&workflows, &opening.workflow).await?;
        let opening = on_a_branch(opening).await?;

        tokio::fs::create_dir_all(&folder)
            .await
            .map_err(in_file(&folder))?;

        // First, as it keeps any other flow out of the folder.
        let journal = open_journal(&folder).await?;
        let file = folder.join(KEPT);

        if tokio::fs::try_exists(&file).await.map_err(in_file(&file))? {
            return Err(RunError::NotNow(format!(
                "{} has a run already",
                folder.display()
            )));
        }

        let queued = SystemTime::now();
        let kept = Kept {
            worktree: opening.worktree.clone(),
            opening,
            state: loaded.workflow.first.clone(),
            seen: 0,
            status: Status::Queued,
            since: Some(queued),
            queued,
            started: Some(false),
            given: false,
            sessions: BTreeMap::new(),
            conversations: BTreeMap::new(),
            began: Vec::new(),
            starting: None,
            earlier: Vec::new(),
            link: None,
        };
        let run = Self {
            runner,
            source,
            publishing: Publishing::new(forge),
            workflows,
            loaded: Ok(loaded),
            journal,
            folder,
            kept,
            at_work: watch::Sender::default(),
            reminders: 0,
            looks: 0,
            asked: None,
            turns: Turns::default(),
            told: None,
            holding: None,
            saying: Arc::default(),
        };

        run.save().await?;
        Ok(run)
    }

    /// Takes the run out of the queue, up to the start of its first agent. When that one does not start, the run is paused.
    ///
    /// # Errors
    ///
    /// When it is not in the queue, it is a ticket whose workflow was not read, or a file of the run cannot be written.
    pub async fn launch(&mut self) -> Result<(), RunError> {
        if self.is_ticket()
            && let Err(problem) = &self.loaded
        {
            return Err(RunError::NotNow(problem.clone()));
        }

        match self.kept.status {
            Status::Queued => {
                self.kept.started = Some(true);
                self.enter().await
            }
            _ => Err(self.not_now("only a run of the queue is launched")),
        }
    }

    /// Keeps the names of the earlier runs of its repository and subject, for its prompts. [`Run::launch`] writes them.
    pub(crate) fn set_earlier(&mut self, earlier: Vec<String>) {
        self.kept.earlier = earlier;
    }

    /// Refuses a run that is no ticket: it was launched, or it is over.
    pub(crate) fn refuse_unless_ticket(&self) -> Result<(), RunError> {
        match self.is_ticket() {
            true => Ok(()),
            false => Err(self.not_now("only a run that was never started is changed")),
        }
    }

    /// What a ticket is to be, once it works on `opening`, or on what it did when there is none. It reads its workflow
    /// again, as the ticket may have been written long ago, and writes nothing. It is at the first state of the workflow,
    /// unless the user sent it to another one, as its journal tells: it stays there.
    ///
    /// # Errors
    ///
    /// When it is no ticket, its workflow is wrong, or its new worktree has no branch. Or when the user sent it to a
    /// state, and `opening` gives another workflow, or the workflow no longer has that state: their words are for it.
    pub(crate) async fn prepare(&self, opening: Option<Opening>) -> Result<Prepared, RunError> {
        self.refuse_unless_ticket()?;

        let before = &self.kept.opening.workflow;
        let opening = match opening {
            Some(opening) => on_a_branch(opening).await?,
            None => self.kept.opening.clone(),
        };
        let loaded = load(&self.workflows, &opening.workflow).await?;
        let was_sent = !self.journal().entries().is_empty();
        let state = self.kept.begins_at(was_sent, &loaded.workflow).to_owned();
        let why = if was_sent && opening.workflow != *before {
            Some("and takes no other workflow")
        } else if !loaded.workflow.states.contains_key(&state) {
            Some("which the workflow no longer has")
        } else {
            None
        };

        if let Some(why) = why {
            return Err(RunError::NotNow(format!(
                "the ticket was sent to the state {state:?} of the workflow {before:?}, {why}: take it away, and \
                 write another one"
            )));
        }

        Ok(Prepared {
            opening,
            loaded,
            state,
        })
    }

    /// Has a ticket be as [`Run::prepare`] gave it, with no other change between the two.
    ///
    /// # Errors
    ///
    /// When its file cannot be written. It is then as it was.
    pub(crate) async fn change(&mut self, prepared: Prepared) -> Result<(), RunError> {
        let Prepared {
            opening,
            loaded,
            state,
        } = prepared;
        let changed = Kept {
            worktree: opening.worktree.clone(),
            opening,
            state,
            ..self.kept.clone()
        };
        let before = (
            mem::replace(&mut self.kept, changed),
            mem::replace(&mut self.loaded, Ok(loaded)),
        );
        let saved = self.save().await;

        if saved.is_err() {
            (self.kept, self.loaded) = before;
            self.changed();
        }

        saved
    }

    /// Opens the run kept in `folder`, after flow stopped. [`Run::advance`] then acts on a report that flow had no time
    /// to act on, and [`Run::look`] sees whether its agent is still there, and still at work. `source` and `forge` do its
    /// tasks with no agent: one under way starts again from its beginning.
    ///
    /// # Errors
    ///
    /// When a file of the run cannot be read, its workflow is wrong, or no longer has the state of a run that has not
    /// ended. A ticket opens all the same: it has no agent at work, and does not start until its workflow is read. One
    /// that the user sent to no state takes the first one of its workflow as it is now.
    pub async fn open_with(
        runner: Runner<H>,
        source: S,
        forge: F,
        workflows: &Path,
        folder: PathBuf,
    ) -> Result<Self, RunError> {
        let (folder, workflows) = (absolute(&folder)?, absolute(workflows)?);
        // First, as another flow may still write the rest.
        let journal = open_journal(&folder).await?;
        let file = folder.join(KEPT);
        let text = tokio::fs::read(&file).await.map_err(in_file(&file))?;
        let mut kept: Kept<H::Session> =
            serde_json::from_slice(&text).map_err(|error| in_file(&file)(error.into()))?;
        let last = lock(&journal).entries().last().cloned();

        // The last thing that happened to the run is the nearest moment that flow knows.
        if kept.since.is_none() {
            let at = last
                .as_ref()
                .and_then(|entry| read_moment(entry.at.as_deref()?));

            kept.since = Some(at.unwrap_or(kept.queued));
        }

        if kept.started.is_none() {
            kept.started = Some(kept.status != Status::Queued || last.is_some());
        }

        let is_over = matches!(kept.status, Status::Ended | Status::Stopped);
        // One that is over and a ticket need it only to go on, and the user can still clean them.
        let mut loaded = match load(&workflows, &kept.opening.workflow).await {
            Ok(loaded) => Ok(loaded),
            Err(error) if is_over || kept.is_ticket() => Err(error.to_string()),
            Err(error) => return Err(error),
        };

        if kept.is_ticket()
            && let Ok(loaded) = &loaded
        {
            kept.state = kept.begins_at(last.is_some(), &loaded.workflow).to_owned();
        }

        // flow stopped after it wrote that the maintainer sent the run to a state, and before it kept it there.
        // A run that is over and has no workflow was not sent: the maintainer sends it again.
        if let Some(Entry {
            n,
            what: What::Restart { state, .. },
            ..
        }) = &last
            && *n > kept.seen
            && (loaded.is_ok() || kept.is_ticket())
        {
            let workflow = loaded.as_ref().ok().map(|loaded| &loaded.workflow);
            let has_task = workflow
                .and_then(|workflow| workflow.states.get(state))
                .map(|state| state.task.is_some());

            let status = match kept.status {
                // `advance` removes its worktree.
                _ if has_task == Some(false) => Status::Ended,
                // It keeps its place in the order of the queue.
                Status::Ended | Status::Queued => Status::Queued,
                // Its agent may have been stopped, and nothing started.
                _ => Status::Paused {
                    why: format!("flow stopped while it sent the run to {state}: restart its task"),
                },
            };

            kept.put(status);
            kept.state.clone_from(state);
            kept.seen = *n;
            kept.given = false;
            kept.link = None;
        }

        // A run that is over has nothing to do at its state: the one where the maintainer sends it is checked then.
        let is_over = matches!(kept.status, Status::Ended | Status::Stopped);

        if !is_over
            && let Ok(found) = &loaded
            && !found.workflow.states.contains_key(&kept.state)
        {
            let state = &kept.state;
            let why = format!("the workflow no longer has the state {state:?}, where the run is");

            if !kept.is_ticket() {
                return Err(RunError::NotNow(why));
            }

            loaded = Err(why);
        }

        if let Err(problem) = &loaded {
            tracing::warn!("{}: {problem}", folder.display());
        }

        // flow stopped after it kept the answer, and before it kept that the agent is at work again.
        if kept.status == Status::Asking
            && last.is_some_and(|entry| matches!(entry.what, What::Answer { .. }))
        {
            kept.put(Status::Working);
        }

        let mut run = Self {
            runner,
            source,
            publishing: Publishing::new(forge),
            workflows,
            loaded,
            journal,
            folder,
            kept,
            at_work: watch::Sender::default(),
            reminders: 0,
            looks: 0,
            asked: None,
            turns: Turns::default(),
            told: None,
            holding: None,
            saying: Arc::default(),
        };

        // The report of an agent of a paused run starts it again, and flow stopped before it kept that.
        if matches!(run.kept.status, Status::Paused { .. })
            && run.conversation().is_some()
            && run.unseen().is_some()
        {
            run.kept.put(Status::Working);
        }

        // What it knew of the checks is gone, and it looks at once.
        if run.is_publishing() {
            run.kept.put(Status::Waiting);
        }

        // The turn of a report that flow had no time to act on, or of a question, may still be under way.
        if (run.unseen().is_some() || run.kept.status == Status::Asking)
            && let Some(conversation) = run.conversation()
        {
            run.turns.reported(conversation);
        }

        if run.kept.status == Status::Working && run.unseen().is_none() {
            run.looks = LOOKS;
        }

        run.tell();
        Ok(run)
    }

    /// Where the run is.
    pub fn status(&self) -> &Status {
        &self.kept.status
    }

    /// Since when it is in its status.
    pub fn since(&self) -> SystemTime {
        self.kept.since.unwrap_or(self.kept.queued)
    }

    /// When it was put in the queue.
    pub(crate) fn queued(&self) -> SystemTime {
        self.kept.queued
    }

    /// Whether it is a ticket: a run in the queue that was never launched. One that ended and went back to the queue is
    /// none.
    pub(crate) fn is_ticket(&self) -> bool {
        self.kept.is_ticket()
    }

    /// Has the run tell each change to `changes`, under the name `name`, once it is written. Gives its view and its
    /// conversations, which the run keeps as they are from now on, before it tells the change.
    pub(crate) fn tell_changes(
        &mut self,
        changes: broadcast::Sender<Change>,
        name: String,
    ) -> (Arc<Mutex<Shown>>, Arc<Mutex<Talks>>) {
        let view = Arc::new(Mutex::new(self.shown(&name)));
        let talks = Arc::new(Mutex::new(self.talks()));

        self.told = Some(Told {
            changes,
            name,
            view: Arc::clone(&view),
            talks: Arc::clone(&talks),
        });
        (view, talks)
    }

    /// What the list reads of it without its lock, under the name `name`.
    fn shown(&self, name: &str) -> Shown {
        Shown {
            detail: self.detail(name),
            queued: self.kept.queued,
            ticket: self.is_ticket().then(|| NewRun::from(&self.kept.opening)),
            problem: self.loaded.as_ref().err().cloned(),
        }
    }

    /// What the user sees of it, under the name `name`.
    pub fn detail(&self, name: &str) -> RunDetail {
        let opening = &self.kept.opening;

        RunDetail {
            run: flow_api::Run {
                name: name.to_owned(),
                workflow: opening.workflow.clone(),
                repo: opening.repo.clone(),
                subject: opening.subject.to_string(),
                title: opening.title.as_ref().map(ToString::to_string),
                state: self.kept.state.clone(),
                status: self.kept.status.clone(),
                since: moment(self.since()),
                asked: self.asked(),
            },
            last_report: self.last_report(),
            worktree: self.worktree().map(|path| path.display().to_string()),
            folder: self.folder.display().to_string(),
        }
    }

    /// The name of its state.
    pub fn state(&self) -> &str {
        &self.kept.state
    }

    /// Whether nothing can go on in it any more.
    pub fn is_over(&self) -> bool {
        matches!(self.kept.status, Status::Ended | Status::Stopped)
    }

    /// The folder where its agents work. It is not there before flow has made it, nor after flow removed it.
    pub fn worktree(&self) -> Option<&Path> {
        self.kept.worktree.as_deref()
    }

    /// The folder where it is kept.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The agent at work, on the task of the state or on one that its agent asked, while it works or waits for an answer.
    /// It tells each change.
    pub fn at_work(&self) -> watch::Receiver<Option<H::Session>> {
        self.at_work.subscribe()
    }

    /// The turns of its agents.
    pub fn turns(&self) -> Turns {
        self.turns.clone()
    }

    /// Each conversation that the run began, in order, with no call to the runner. One is live while the process of its
    /// agent runs: it is the last one of its agent, whose agent is at work or keeps its conversation. A run kept before
    /// flow kept them gives first the conversations that its kept agents go on with, with no time.
    pub fn conversations(&self) -> Vec<Conversation> {
        let talks = self.talks().conversations;

        talks.into_iter().map(|(talk, _)| talk).collect()
    }

    /// What it shows of the conversations of its agents: each one, with the worktree of its agent, where the program of
    /// the agent keeps it. A conversation that the run began before flow kept its worktree is in the one of the run.
    fn talks(&self) -> Talks {
        let began = &self.kept.began;
        let older = self.kept.conversations.iter();
        let older = older.filter(|(_, id)| !began.iter().any(|began| began.id == **id));
        let older =
            older.map(|(agent, id)| (agent.as_str(), *id, None, self.kept.worktree.as_deref()));
        let began = began.iter().map(|began| {
            let worktree = Some(began.worktree.as_path());

            (began.agent.as_str(), began.id, Some(began.at), worktree)
        });
        let all: Vec<_> = older.chain(began).collect();
        let conversations = all
            .iter()
            .enumerate()
            .map(|(i, &(agent, id, at, worktree))| {
                let is_last = !all[i + 1..].iter().any(|later| later.0 == agent);
                let talk = Conversation {
                    id: id.to_string(),
                    agent: agent.to_owned(),
                    began: at.map(moment),
                    live: is_last && self.kept.sessions.contains_key(agent),
                };

                (talk, worktree.map(Path::to_owned))
            });

        Talks {
            conversations: conversations.collect(),
        }
    }

    /// The words of the user that it sends, which [`crate::Runs`] reads without the lock of the run.
    pub(crate) fn saying(&self) -> Arc<Mutex<Vec<String>>> {
        Arc::clone(&self.saying)
    }

    /// Its journal, which [`crate::Runs`] reads without the lock of the run.
    pub(crate) fn shared_journal(&self) -> Arc<Mutex<Journal>> {
        Arc::clone(&self.journal)
    }

    /// The name of the conversation that has the task under way, when it is there: the one of the task of the state, or
    /// of a task that its agent asked.
    pub fn conversation(&self) -> Option<&str> {
        let (_, agent) = self.floor().ok()?;
        let talk = self.kept.sessions.get(&agent)?;

        self.kept.given.then_some(talk.name.as_str())
    }

    /// The task that the agent of the state asked, while the task asked is the one under way: once the run has acted on
    /// the report that asks, until a task reports its end, such as the answer, or the user sends the run to a state.
    /// None while no agent has the run, as when it is paused or over.
    fn asked(&self) -> Option<String> {
        let (under_way, _) = self.under_way()?;
        let (of_state, _) = self.task().ok()?;

        (under_way != of_state).then_some(under_way)
    }

    /// What it works on.
    pub fn opening(&self) -> &Opening {
        &self.kept.opening
    }

    /// What the maintainer must know of it, under the name `name`, or `None` while there is nothing.
    pub(crate) fn news(&self, name: &str) -> Option<News> {
        if matches!(
            self.kept.status,
            Status::Queued | Status::Working | Status::Waiting | Status::Stopped
        ) {
            return None;
        }

        Some(News {
            run: name.to_owned(),
            subject: format!("{} {}", self.kept.opening.repo, self.kept.opening.subject),
            status: self.kept.status.clone(),
            last_report: self.last_report(),
            worktree: self.worktree().map(Path::to_owned),
        })
    }

    /// The last report of its agents.
    pub fn last_report(&self) -> Option<Report> {
        let journal = self.journal();
        let mut last = journal.entries().iter().rev();

        last.find_map(|entry| match &entry.what {
            What::Report { report, .. } => Some(report.clone()),
            _ => None,
        })
    }

    /// Every entry of its journal, in order.
    pub fn entries(&self) -> Vec<Entry> {
        self.journal().entries().to_vec()
    }

    /// Takes the report of the agent at work, from its conversation `conversation`, and keeps it with the ids that flow
    /// gives to its points that leave them out, which it gives, in the order of the points. The run does not act on it
    /// yet: [`Run::advance`] does, which may take a while, and the agent need not wait for it.
    ///
    /// Only the conversation that has the run reports: another one, such as the agent that asked while the task asked
    /// works, would give its report under a task that is not its own. An agent that asked may report too, from the
    /// conversation that has the run: flow may have stopped after it sent the answer, and before it kept it. So may one
    /// that is still there in a paused run, such as after the end of a command that it had started.
    ///
    /// # Errors
    ///
    /// [`RunError::Report`] when the report is wrong: the agent mends it and gives it again. [`RunError::NotNow`] when
    /// the run waits for no report from `conversation`.
    pub async fn report(
        &mut self,
        conversation: &str,
        report: Report,
    ) -> Result<Vec<Given>, RunError> {
        // Nothing invites it to mend its report: under another task, it would be taken as the report of that task.
        if self.conversation() != Some(conversation) {
            return Err(RunError::NotNow(
                "the run is not at the task of this conversation: end your turn, and send no other report".to_owned(),
            ));
        }

        self.refuse_unless_waiting("no task waits for a report")?;

        let (task, agent) = self.floor()?;
        let (of_state, asker) = self.task()?;
        let head = git::head(self.desk()?).await?;

        let workflow = &self.loaded().workflow;
        // A run decides once in a turn of an agent: a memory of its own for each decision costs little, and there is
        // none to keep in step with the journal, or with the workflow when it is read again.
        let checked = check(
            &report,
            &task,
            &head,
            self.journal().entries(),
            &mut workflow.memory(),
            workflow,
        );

        let Checked { report, given } = match checked {
            Ok(checked) => checked,
            Err(CheckError::Refused(refused)) => return Err(RunError::Report(refused)),
            // The workflow is wrong, not the report. It is not kept, as no guard may act on a report that the workflow
            // has not checked: the maintainer mends the workflow, then starts the task again. The agent must not mend
            // what is not wrong.
            Err(CheckError::Value(error)) => {
                let why = format!(
                    "{error}: mend the workflow, start flow again for it to read it, then restart the task"
                );

                self.pause(why).await?;

                return Err(RunError::NotNow(format!(
                    "the workflow cannot check this report, as {error}. The run waits for the maintainer: end your \
                     turn, and send no other report"
                )));
            }
        };

        // The end of a task that was asked is the answer to the agent that asked.
        let answers = (task != of_state && report.outcome.is_finished()).then_some(asker);

        self.push(agent, What::Report { report, answers }).await?;
        self.looks = 0;

        if let Some(conversation) = self.conversation() {
            self.turns.reported(conversation);
        }

        // Not saved here: the report is kept, so it must not be refused any more. `advance` saves what comes of it.
        if matches!(self.kept.status, Status::Paused { .. }) {
            self.kept.put(Status::Working);
            self.tell();
            self.changed();
        }

        Ok(given)
    }

    /// Acts on the last report, when it was not done yet: goes to the next state and starts its task, or waits for the
    /// maintainer. What fails on the way pauses the run.
    ///
    /// # Errors
    ///
    /// When a file of the run cannot be written.
    pub async fn advance(&mut self) -> Result<(), RunError> {
        let Some(Unseen {
            n,
            outcome,
            summary,
            is_answer,
        }) = self.unseen()
        else {
            return Ok(());
        };

        if !self.has_agent() && !self.is_publishing() {
            return Ok(());
        }

        match outcome {
            Outcome::NeedsDecision => {
                self.kept.seen = n;
                self.set(Status::Asking).await
            }
            // The task asked has the run until its answer, as the journal tells from now on.
            Outcome::NeedsAnswer => {
                self.kept.seen = n;
                self.enter().await
            }
            // With no agent, the work is red, and the workflow says what comes next.
            Outcome::Failed if self.published().is_none() => {
                self.kept.seen = n;
                self.pause(summary).await
            }
            Outcome::Done | Outcome::NothingToDo if is_answer => self.answer(n).await,
            Outcome::Done | Outcome::NothingToDo | Outcome::Failed => self.leave(n).await,
        }
    }

    /// Gives the report `n`, the answer of a task that was asked, to the agent that asked, which goes on with its task: in
    /// its conversation, which a new process takes on when the agent keeps it and its process has ended. The agent that
    /// answered is stopped first, unless it keeps its conversation. While one is not, or the answer does not reach the one
    /// that asked, the run is paused with the answer to give.
    async fn answer(&mut self, n: i64) -> Result<(), RunError> {
        let (from, text) = {
            let journal = self.journal();
            let entry =
                &journal.entries()[usize::try_from(n - 1).expect("an entry is numbered from 1")];
            let What::Report { report, .. } = &entry.what else {
                unreachable!("an answer is a report");
            };
            let points = match report.points.is_empty() {
                true => String::new(),
                false => {
                    let points = serde_json::to_string(&report.points).expect("points are texts");

                    format!("\n\n{points}")
                }
            };
            let text = format!(
                "The task `{}` answers your question:\n\n{}{points}\n\nGo on with your task.",
                report.task, report.summary
            );

            (entry.from.clone(), text)
        };
        let workflow = &self.loaded().workflow;
        let is_kept = workflow
            .agents
            .get(&from)
            .is_some_and(|agent| !agent.stateless);

        if !is_kept && let Err(error) = self.dismiss(vec![from]).await {
            return self.hold(error.to_string()).await;
        }

        let (task, asker) = self.task()?;
        let is_there = match self.is_there(&asker).await {
            Ok(is_there) => is_there,
            Err(error) => return self.hold(error.to_string()).await,
        };

        // Its task starts again in a new conversation, which reads the answer in the memory.
        if !is_there && self.resumable(&asker).is_none() {
            self.kept.sessions.remove(&asker);
            self.kept.seen = n;
            self.kept.given = false;

            return self
                .pause(format!(
                    "the agent of {task} ended before the answer to its question: restart its task"
                ))
                .await;
        }

        if is_there {
            // What the run is when flow stops during the send: the agent may have the answer, and must not get it
            // twice. Its report goes on from there, as for any agent of a paused run.
            let before = self.kept.seen;

            let why = format!(
                "flow stopped while it gave the agent of {task} the answer to its question, which it may have: tell it \
                 to go on, or restart its task"
            );

            self.kept.seen = n;
            self.kept.given = true;
            self.hold_in_file(why, true).await?;

            let reached = self.reach(&task, &asker, true, Some(&text)).await;

            self.holding = None;

            if let Err(error) = reached {
                self.kept.seen = before;

                return self.hold(error.to_string()).await;
            }
        } else {
            // The answer stays to give until the new process has it: after an error, a restart gives it.
            let why = format!(
                "flow stopped while the agent of {task} started again with the answer to its question: it may be \
                 there, unknown to flow: restart its task"
            );

            if self.start_again(&task, &asker, &text, why).await?.is_err() {
                return Ok(());
            }

            self.kept.seen = n;
        }

        self.reminders = 0;
        self.looks = 0;
        self.set(Status::Working).await
    }

    /// Pauses the run with `why`, its task not given, after a start or an answer that failed, as its file is while an
    /// agent starts. No report starts the run again then, as one of an agent of a paused run does: an agent that flow does not
    /// know may be there, and a restart stops the one it knows first.
    async fn hold(&mut self, why: String) -> Result<(), RunError> {
        self.kept.given = false;
        self.pause(why).await
    }

    /// Writes the run to its file as paused with `why`, its task `given` or not, while a start or an answer is under way,
    /// as flow that stops then must find it: an agent that it does not know may be there, or have the answer. Each save
    /// writes it so until the caller sets `holding` back to `None`, at the end. The run in memory, its view and its changes
    /// stay as they were meanwhile: it is not paused, and it holds its lock until the end, so nothing else reads it. When
    /// the file cannot be written, the run is paused so in memory too, as before.
    async fn hold_in_file(&mut self, why: String, given: bool) -> Result<(), RunError> {
        self.holding = Some(Holding {
            why: why.clone(),
            given,
        });

        if self.save().await.is_ok() {
            return Ok(());
        }

        self.holding = None;
        self.kept.given = given;
        self.pause(why).await
    }

    /// Gives `first` to `agent`, whose process has ended, in a new one, as [`Run::reach`] does. Its file holds it with
    /// `why` while it starts, as [`Run::hold_in_file`] says, and its task is given once it has started. When the start
    /// fails, the run is held with its error, which it gives.
    ///
    /// # Errors
    ///
    /// When a file of the run cannot be written.
    async fn start_again(
        &mut self,
        task: &str,
        agent: &str,
        first: &str,
        why: String,
    ) -> Result<Result<(), RunError>, RunError> {
        self.hold_in_file(why, false).await?;

        let reached = self.reach(task, agent, false, Some(first)).await;

        self.holding = None;

        if let Err(error) = reached {
            self.hold(error.to_string()).await?;

            return Ok(Err(error));
        }

        self.kept.given = true;
        Ok(Ok(()))
    }

    /// Gives the words of the maintainer to the agent: the answer to its question, or a message while it works. A paused run
    /// whose agent is still there goes on with it. So does one whose agent keeps its conversation, and has ended: a new
    /// process goes on with it, with the words as its first message.
    ///
    /// # Errors
    ///
    /// When they have nothing but blanks, no agent is there to read them, or they did not reach it. They are then not in
    /// the journal. When a new process did not start, the run is paused, and its task is no longer given: a restart gives
    /// it again.
    pub async fn say(&mut self, words: &str) -> Result<(), RunError> {
        // A new process would get no first prompt, and its runner would take it for a conversation that it no longer has.
        if words.trim().is_empty() {
            return Err(self.not_now("the words have nothing but blanks"));
        }

        // Before its agent has its task, it may be there, unknown to flow.
        let has_task = !self.is_over() && self.kept.given && self.unseen().is_none();

        if !has_task {
            return Err(self.not_now("no agent is there to read it"));
        }

        let (task, agent) = self.floor()?;
        let is_answer = self.kept.status == Status::Asking;

        let is_there = self.is_there(&agent).await?;
        let said = words.trim().to_owned();

        // The agent may write the words in its conversation before the journal holds them.
        lock(&self.saying).push(said.clone());

        let reached = async {
            if is_there {
                self.reach(&task, &agent, true, Some(words)).await
            } else if self.resumable(&agent).is_some() {
                let why = format!(
                    "flow stopped while the agent of {task} started again: it may be there, unknown to flow: restart its task"
                );

                self.start_again(&task, &agent, words, why).await?
            } else {
                Err(self.not_now("its agent has ended, restart its task or stop the run"))
            }
        };

        if let Err(error) = reached.await {
            // After another error, they may have reached the agent, which then writes them in its conversation: they are
            // still the user's.
            let is_lost = matches!(
                error,
                RunError::NotNow(_)
                    | RunError::Runner(RunnerError::Refused { .. } | RunnerError::Start(_))
            );

            if is_lost {
                self.unsay(&said);
            }

            return Err(error);
        }

        self.reminders = 0;
        self.looks = 0;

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
        self.unsay(&said);
        self.set(Status::Working).await
    }

    /// Takes `said` out of the words being sent, once.
    fn unsay(&self, said: &str) {
        let mut saying = lock(&self.saying);

        if let Some(at) = saying.iter().position(|words| words == said) {
            saying.remove(at);
        }
    }

    /// Sees whether the agent is still there, and pauses the run when it is not. With no agent, sees where the pull request
    /// of the run is, and goes on from there. The first times after [`Run::open`], asks an
    /// agent at rest for its report, as the end of its turn came while flow was not there.
    ///
    /// # Errors
    ///
    /// When the runner cannot say, the agent cannot be asked, or a file of the run cannot be written. The next look then
    /// does it all again.
    pub async fn look(&mut self) -> Result<(), RunError> {
        if self.is_publishing() {
            return self.look_at_publishing().await;
        }

        if !self.is_waiting() {
            return Ok(());
        }

        if self.published().is_some() {
            return self.pause(self.changed_hands()).await;
        }

        let (task, agent) = self.floor()?;

        if self.is_there(&agent).await? {
            return self.ask_if_stopped(&task, &agent).await;
        }

        self.kept.sessions.remove(&agent);
        self.pause(format!("the agent of {task} ended with no report"))
            .await
    }

    /// Asks `agent` for the report of `task`, when it is at rest and nothing told flow so. It never pauses the run: a command
    /// may still wake the agent, which only the end of its next turn tells.
    async fn ask_if_stopped(&mut self, task: &str, agent: &str) -> Result<(), RunError> {
        if self.looks == 0 {
            return Ok(());
        }

        let talk = &self.kept.sessions[agent];
        let is_at_rest = self.runner.host.is_at_rest(&talk.session).await;

        if is_at_rest.map_err(RunError::Runner)? {
            // Before, as the agent may read it, and end its turn, while the runner still sends it.
            let asked = Instant::now();

            self.send(talk, &reminder(task)).await?;
            self.asked = Some(asked);
            self.reminders += 1;
            self.looks = 0;
        } else {
            self.looks -= 1;
        }

        Ok(())
    }

    /// Whether [`Run::look`] must still see if the agent ended its turn while flow was not there.
    pub(crate) fn is_to_look_again(&self) -> bool {
        self.looks > 0
    }

    /// Whether [`Run::look`] asked the agent for its report after `moment`. The end of a turn that came to flow before has
    /// its answer already.
    pub(crate) fn has_asked_since(&self, moment: Instant) -> bool {
        self.asked.is_some_and(|asked| asked > moment)
    }

    /// Takes the end of a turn of `conversation`, which had given no report: see [`Turns::end`]. When its task has no report
    /// and nothing wakes it, gives what to tell it, or pauses the run when it was told already.
    ///
    /// # Errors
    ///
    /// When a file of the run cannot be written.
    pub async fn turn_ended(
        &mut self,
        conversation: &str,
        turn: Turn,
    ) -> Result<Option<String>, RunError> {
        // One that asked waits for the answer. One that was stopped, or that keeps its conversation while another works, has
        // no task.
        if self.kept.status != Status::Working
            || !self.is_waiting()
            || self.conversation() != Some(conversation)
        {
            return Ok(None);
        }

        self.looks = 0;

        let (task, _) = self.floor()?;
        let why = match turn {
            Turn::Waits => return Ok(None),
            Turn::Over { .. } if self.reminders < REMINDERS => {
                self.reminders += 1;

                return Ok(Some(reminder(&task)));
            }
            Turn::Over { words } => {
                format!("the agent of {task} stopped with no report. Its last words: {words}")
            }
            Turn::Cut { why } => format!("the agent of {task} was cut: {why}"),
        };

        self.pause(why).await?;
        Ok(None)
    }

    /// Starts the task of a paused run again: its agent is stopped, then goes on in its conversation when it keeps it, else
    /// starts a new one. When the task was done, and the run could not leave its state, goes on from its report instead.
    ///
    /// # Errors
    ///
    /// When the run is not paused, or its agent is still there and cannot be stopped.
    pub async fn restart(&mut self) -> Result<(), RunError> {
        if !matches!(self.kept.status, Status::Paused { .. }) {
            return Err(self.not_now("only a paused run is restarted"));
        }

        if self.unseen().is_some() {
            self.kept.put(match self.published() {
                Some(_) => Status::Waiting,
                None => Status::Working,
            });
            self.changed();

            return self.advance().await;
        }

        let over = match self.floor() {
            Ok((_, agent)) => vec![agent],
            // No agent does the task. One that did it before the workflow changed may still be at work, and flow is about
            // to rebase the worktree: it goes on with its conversation at its next task.
            Err(_) => self.agents(),
        };

        self.dismiss(over).await?;
        self.enter().await
    }

    /// Has the run go on at `state`, with its journal, and do its task there. The journal keeps the maintainer's `words`,
    /// with the state, before the run goes on. The agent of the task is stopped first, and so are those that do not keep
    /// their conversation, as when the run leaves a state. A run that ended goes back to the queue, at the place it had in
    /// its order, and goes on in its worktree once it has a place. One in the queue stays there.
    ///
    /// # Errors
    ///
    /// When the workflow has no such state, or is wrong for a run that ended or a ticket, the run is stopped, its worktree
    /// is gone, or an agent cannot be stopped: the run is then paused, as [`Run::stop`] does.
    pub async fn restart_at(&mut self, state: &str, words: &str) -> Result<(), RunError> {
        // It goes back to the queue, or is a ticket there: it takes its workflow as its files are now. That one may no
        // longer have the state where the run is: it is kept only once the run leaves it.
        let reread = match self.kept.status == Status::Ended || self.is_ticket() {
            true => Some(load(&self.workflows, &self.kept.opening.workflow).await?),
            false => None,
        };
        let Some(loaded) = reread.as_ref().or(self.loaded.as_ref().ok()) else {
            return Err(self.not_now("a stopped run does not go on"));
        };

        if !loaded.workflow.states.contains_key(state) {
            let workflow = &self.kept.opening.workflow;

            return Err(RunError::NotNow(format!(
                "the workflow {workflow:?} has no state {state:?}"
            )));
        }

        if self.kept.status == Status::Stopped {
            return Err(self.not_now("a stopped run does not go on"));
        }

        // An ended run goes on in its worktree, which stays until the maintainer cleans the run. One removed by hand is
        // forgotten, as `clean` would.
        if self.kept.status == Status::Ended {
            self.forget_gone().await?;

            if self.worktree().is_none() {
                return Err(self.not_now("its worktree was removed: start a new run"));
            }
        }

        self.check_worktree().await?;

        let before = reread.map(|reread| mem::replace(&mut self.loaded, Ok(reread)));
        // As in `restart`, one may still be at work on a task that no agent does any more.
        let may_be_at_work =
            matches!(self.kept.status, Status::Paused { .. }) && self.published().is_some();
        let mut over = match may_be_at_work {
            true => self.agents(),
            false => self.over_at(state),
        };

        // Its agent is at work on the task, or may be: one whose report is in has done it, unless it asked another task,
        // and waits for the answer. The agent of a task that it asked is at work on it while the journal has the question,
        // once the run gave it. One that is over has no task.
        if !self.is_over() {
            let unseen = self.unseen();
            // The whole journal: a question that the run has not acted on yet is there too, and its agent waits.
            let question = asked(self.journal().entries()).map(|(to, _)| to.to_owned());
            let waits = question.is_some() || unseen.as_ref().is_none_or(|unseen| unseen.is_answer);
            let is_given = unseen
                .as_ref()
                .is_none_or(|unseen| unseen.outcome != Outcome::NeedsAnswer);
            let workflow = &self.loaded().workflow;
            let answers = question
                .filter(|_| is_given)
                .and_then(|to| workflow.tasks.get(&to)?.agent.clone());
            let at_work = [
                self.task().ok().filter(|_| waits).map(|(_, agent)| agent),
                answers,
            ];

            for agent in at_work.into_iter().flatten() {
                if !over.contains(&agent) {
                    over.push(agent);
                }
            }
        }

        if let Err(error) = self.dismiss(over).await {
            // The report of one that is still there must not start the run again.
            self.kept.given = false;
            self.pause(error.to_string()).await?;

            return Err(error);
        }

        let what = What::Restart {
            state: state.to_owned(),
            words: words.to_owned(),
        };

        let pushed = self.push(crate::journal::MAINTAINER.to_owned(), what).await;

        if let Err(error) = pushed {
            // It stays at its state, which the workflow just read may not have.
            if let Some(before) = before {
                self.loaded = before;
                // The push told the change with the other one: a ticket would seem to be in the queue, and never start.
                self.changed();
            }

            return Err(error);
        }

        let n = self.journal().entries().len() as i64;

        // A report before it is not acted on: the run leaves its task.
        self.kept.seen = n;
        self.kept.state = state.to_owned();
        self.kept.given = false;
        self.kept.link = None;

        match self.kept.status {
            // It goes before the runs put in the queue after it: the maintainer sends it on when they choose.
            Status::Ended => self.set(Status::Queued).await,
            Status::Queued => self.save().await,
            _ => self.enter().await,
        }
    }

    /// Stops the run and its agents. Its branch, its worktree and its folder stay.
    ///
    /// # Errors
    ///
    /// When the run is over, or an agent cannot be stopped: the others are, and the run is paused.
    pub async fn stop(&mut self) -> Result<(), RunError> {
        if self.is_over() {
            return Err(self.not_now("it is over"));
        }

        if let Err(error) = self.dismiss(self.agents()).await {
            // The report of one that is still there must not start the run again.
            self.kept.given = false;
            self.pause(error.to_string()).await?;

            return Err(error);
        }

        self.set(Status::Stopped).await
    }

    /// Goes from the state whose task is over, with the report `n`, to the next one. The agents that are not kept are
    /// stopped first. While one is not, or a guard has no value, the run stays in its state, with its report to act on.
    /// A run that took no place, as no agent did its task, goes back to the queue before an agent does the next one.
    async fn leave(&mut self, n: i64) -> Result<(), RunError> {
        // Its task is done, even when the run cannot leave the state yet.
        self.kept.given = false;

        let next = {
            let workflow = &self.loaded().workflow;
            let next = workflow.next(
                self.current(),
                self.journal().entries(),
                &mut workflow.memory(),
            );

            next.map(|next| next.map(|transition| transition.to.clone()))
        };
        let to = match next {
            Ok(to) => to.unwrap_or_else(|| self.kept.state.clone()),
            Err(error) => return self.pause(error.to_string()).await,
        };

        if let Err(error) = self.dismiss(self.over_at(&to)).await {
            return self.pause(error.to_string()).await;
        }

        let had_place = self.published().is_none();

        self.kept.seen = n;
        self.kept.state = to;
        self.kept.link = None;

        match had_place || self.task().is_err() {
            true => self.enter().await,
            false => self.set(Status::Queued).await,
        }
    }

    /// The agents to stop before the run goes to the state `to`: all of them when it ends the run, else those that do not
    /// keep their conversation.
    fn over_at(&self, to: &str) -> Vec<String> {
        let workflow = &self.loaded().workflow;
        let is_end = workflow.states[to].task.is_none();
        let is_kept = |name: &str| {
            workflow
                .agents
                .get(name)
                .is_some_and(|agent| !agent.stateless)
        };
        let mut agents = self.agents();

        agents.retain(|name| is_end || !is_kept(name));
        agents
    }

    /// Starts the task under way, the one of the state or one that its agent asked, or ends the run when the state has
    /// none.
    async fn enter(&mut self) -> Result<(), RunError> {
        // It waits for the maintainer, in its worktree, until they clean it.
        if self.current().task.is_none() {
            return self.set(Status::Ended).await;
        }

        if self.published().is_some() {
            return self.enter_publishing().await;
        }

        let why = "flow stopped while the task started: its agent may be there, unknown to flow";
        // The run is at the task of its state while a task that its agent asked works for it.
        let is_of_state = self.floor()? == self.task()?;

        self.hold_in_file(why.to_owned(), false).await?;

        let begun = self.begin().await;

        self.holding = None;

        match begun {
            Ok(()) => {
                self.kept.given = true;

                // The task of the state is under way from now on, though the run was at work before it.
                if is_of_state {
                    self.kept.since = Some(SystemTime::now());
                }

                self.set(Status::Working).await
            }
            Err(error) => self.hold(error.to_string()).await,
        }
    }

    /// Gives the task under way to its agent.
    async fn begin(&mut self) -> Result<(), RunError> {
        self.reminders = 0;
        self.looks = 0;
        self.settle_in().await?;

        let (task, agent) = self.floor()?;
        let is_there = self.is_there(&agent).await?;

        self.reach(&task, &agent, is_there, None).await
    }

    /// Makes the worktree of a run that has none, and sees that it is there.
    async fn settle_in(&mut self) -> Result<(), RunError> {
        if self.kept.worktree.is_none() {
            let (repo, name) = (&self.kept.opening.repo, self.name());
            let made = self.source.make_worktree(repo, &name).await;

            self.kept.worktree = Some(made.map_err(RunError::Source)?);
            self.save().await?;
        }

        self.check_worktree().await
    }

    /// Gives `first`, or else the prompt of `task`, to `agent`: to its process when it still runs; else to its
    /// conversation, which a new process goes on with, when the agent keeps it; else to a new conversation, which reads
    /// the prompt of `task`, then `first`. The prompt is filled for a new conversation only.
    ///
    /// A conversation that cannot be taken on again, as its program no longer has it, is lost: a new one begins, and the
    /// journal says so. Only once the runner says that the agent did not start, as it would else run twice.
    ///
    /// No agent runs twice: a new process starts only once the last one has ended, as `is_there` says.
    async fn reach(
        &mut self,
        task: &str,
        agent: &str,
        is_there: bool,
        first: Option<&str>,
    ) -> Result<(), RunError> {
        if is_there {
            let text = match first {
                Some(first) => first.to_owned(),
                None => self.prompt(task, None, true).await?.2,
            };

            return self.send(&self.kept.sessions[agent], &text).await;
        }

        let Some(id) = self.resumable(agent) else {
            return self.start(task, agent, first, None).await;
        };

        match self.start(task, agent, first, Some(id)).await {
            Err(RunError::Runner(error @ RunnerError::Start(_))) => {
                self.start(task, agent, first, None).await?;

                let why = error.to_string();

                self.push(agent.to_owned(), What::Lost { why }).await
            }
            started => started,
        }
    }

    /// Starts a process of `agent`, whose first prompt is `first`, or else the prompt of `task`: in the conversation
    /// `resumed`, or else in a new one, which reads the prompt of `task`, then `first`.
    async fn start(
        &mut self,
        task: &str,
        agent: &str,
        first: Option<&str>,
        resumed: Option<Uuid>,
    ) -> Result<(), RunError> {
        self.settle().await?;

        let (name, prompt, _) = self.prompt(task, first, resumed.is_some()).await?;
        let system = &self.loaded().systems[agent];
        let file = self.folder.join("systems").join(format!("{agent}.md"));

        write(&file, system).await?;

        let has_system = !system.is_empty();

        self.kept.starting = Some(Starting {
            agent: agent.to_owned(),
            conversation: name.clone(),
        });
        self.save().await?;

        let opening = &self.kept.opening;
        let id = resumed.unwrap_or_else(Uuid::new_v4);
        let settings = &self.loaded().workflow.agents[agent];
        let start = Start {
            run: &self.name(),
            title: &format!("{} {} {task}", opening.repo, opening.subject),
            worktree: self.desk()?,
            conversation: &name,
            id,
            resume: resumed.is_some(),
            agent: settings,
            system: has_system.then_some(file.as_path()),
            prompt: &prompt,
        };
        let is_kept = !settings.stateless;
        // Its real path, as the program of the agent names its files after it: a link may be gone when they are read.
        let worktree = tokio::fs::canonicalize(start.worktree).await;
        let worktree = worktree.unwrap_or_else(|_| start.worktree.to_owned());
        let started = self.runner.start(start).await;

        // After another error, the agent may run.
        if matches!(started, Ok(_) | Err(RunnerError::Start(_))) {
            self.kept.starting = None;
        }

        let session = started.map_err(RunError::Runner)?;

        // Only once it has started: one that a stop of flow cuts leaves no conversation to go on with.
        if is_kept {
            self.kept.conversations.insert(agent.to_owned(), id);
        }

        if !self.kept.began.iter().any(|began| began.id == id) {
            self.kept.began.push(Began {
                agent: agent.to_owned(),
                id,
                at: SystemTime::now(),
                worktree,
            });
        }

        self.kept
            .sessions
            .insert(agent.to_owned(), Talk { name, session });
        Ok(())
    }

    /// Writes the prompt of a try of `task`, with a folder of its own: `first`, or else the prompt of `task`, to a
    /// conversation that `goes_on`; else the prompt of `task`, filled for a new conversation, then `first`. Gives the name
    /// of the conversation of the try, its file, and its text.
    async fn prompt(
        &self,
        task: &str,
        first: Option<&str>,
        goes_on: bool,
    ) -> Result<(String, PathBuf, String), RunError> {
        let name = format!("{}-{task}", self.journal().entries().len() + 1);
        let (name, scratch) = new_folder(&self.folder.join("scratch"), &name).await?;
        let file = self.folder.join("prompts").join(format!("{name}.md"));
        let text = match first {
            Some(first) if goes_on => first.to_owned(),
            Some(first) => format!("{}\n\n{first}", self.fill(task, &scratch, true).await?),
            None => self.fill(task, &scratch, !goes_on).await?,
        };

        write(&file, &text).await?;
        Ok((name, file, text))
    }

    /// The id of the conversation that a new process of `agent` would go on with: when it keeps it, and flow knows its id.
    fn resumable(&self, agent: &str) -> Option<Uuid> {
        let workflow = &self.loaded().workflow;
        let is_kept = workflow
            .agents
            .get(agent)
            .is_some_and(|agent| !agent.stateless);

        self.kept
            .conversations
            .get(agent)
            .copied()
            .filter(|_| is_kept)
    }

    /// Sends `text` to an agent, in a turn of its own after a report.
    async fn send(&self, talk: &Talk<H::Session>, text: &str) -> Result<(), RunError> {
        self.turns.ended(&talk.name).await;

        let sent = self.runner.host.send(&talk.session, text).await;

        sent.map_err(RunError::Runner)
    }

    /// The end of a run that ended or was stopped, once the maintainer is done with it: removes the worktree that flow
    /// made, without force. A worktree of the maintainer stays. [`Runs::clean`](crate::Runs::clean) then puts its folder
    /// away.
    ///
    /// # Errors
    ///
    /// When the run is not over, or its worktree stays, such as for changes that are in no commit: the run is then as it
    /// was.
    pub async fn clean(&mut self) -> Result<(), RunError> {
        if !self.is_over() {
            return Err(
                self.not_now("only a run that ended or was stopped is cleaned: stop it first")
            );
        }

        if let Some(made) = self.left() {
            remove_made(&self.source, made).await?;
            self.kept.worktree = None;
            self.save().await?;
        }

        Ok(())
    }

    /// The worktree that no other run can have: until the end of the run, and then the one that flow made, until the
    /// maintainer cleans the run.
    pub(crate) fn taken(&self) -> Option<&Path> {
        match self.is_over() {
            true => self.left(),
            false => self.worktree(),
        }
    }

    /// The worktree that flow made, while it is there.
    fn left(&self) -> Option<&Path> {
        match self.kept.opening.worktree {
            Some(_) => None,
            None => self.worktree(),
        }
    }

    /// Forgets the worktree that flow made, when its folder is gone, as removed by hand.
    async fn forget_gone(&mut self) -> Result<(), RunError> {
        let Some(worktree) = self.left() else {
            return Ok(());
        };

        if tokio::fs::try_exists(worktree)
            .await
            .map_err(in_file(worktree))?
        {
            return Ok(());
        }

        self.kept.worktree = None;
        self.save().await
    }

    /// Refuses a worktree whose folder is gone, as removed by hand: flow does not make it again, as it would not have its
    /// work.
    async fn check_worktree(&self) -> Result<(), RunError> {
        let Some(worktree) = self.worktree() else {
            return Ok(());
        };

        match tokio::fs::try_exists(worktree).await {
            Ok(true) => Ok(()),
            Ok(false) => Err(self.not_now(&format!("its worktree {} is gone", worktree.display()))),
            Err(error) => Err(in_file(worktree)(error)),
        }
    }

    /// The worktree of a task.
    fn desk(&self) -> Result<&Path, RunError> {
        self.worktree()
            .ok_or_else(|| self.not_now("it has no worktree"))
    }

    /// Its name, which is the one of its folder.
    fn name(&self) -> String {
        let name = self.folder.file_name().unwrap_or_default();

        name.to_string_lossy().into_owned()
    }

    /// The prompt of `task`, filled, for a new conversation when `stateless`.
    async fn fill(&self, task: &str, scratch: &Path, stateless: bool) -> Result<String, RunError> {
        let (opening, worktree) = (&self.kept.opening, self.desk()?);
        let facts = Facts {
            repo: opening.repo.clone(),
            subject: opening.subject.to_string(),
            brief: opening.brief.to_string(),
            worktree: worktree.display().to_string(),
            branch: git::branch(worktree).await?,
            head: git::head(worktree).await?,
            scratch: scratch.display().to_string(),
            language: opening.language.clone(),
            stateless,
            earlier: self.kept.earlier.clone(),
        };
        let (prompt, workflow) = (&self.loaded().prompts[task], &self.loaded().workflow);

        prompt
            .fill(
                workflow,
                self.journal().entries(),
                &mut workflow.memory(),
                &facts,
            )
            .map_err(RunError::Value)
    }

    /// Whether `agent` has a conversation that still runs.
    async fn is_there(&self, agent: &str) -> Result<bool, RunError> {
        match self.kept.sessions.get(agent) {
            Some(talk) => self
                .runner
                .host
                .is_running(&talk.session)
                .await
                .map_err(RunError::Runner),
            None => Ok(false),
        }
    }

    /// Stops the agent that a start cut by a stop of flow, or that gave no answer, may have left. flow never takes it on:
    /// what its first prompt says may be past. Once it is stopped, or none runs, the start is no longer under way.
    ///
    /// # Errors
    ///
    /// When the runner cannot say whether it runs, or it cannot be stopped: the start is then still under way.
    async fn settle(&mut self) -> Result<(), RunError> {
        let Some(Starting {
            agent,
            conversation,
        }) = self.kept.starting.clone()
        else {
            return Ok(());
        };
        let found = self.runner.host.find(self.desk()?, &conversation).await;

        if let Some(session) = found.map_err(RunError::Runner)? {
            let stopped = self.runner.host.stop(&session).await;

            stopped.map_err(|error| RunError::Stop(vec![(agent, error)]))?;
            self.turns.end(&conversation);
        }

        self.kept.starting = None;
        self.save().await
    }

    /// Stops each of `agents` that has a conversation, and the one that a start may have left. One that cannot be stopped
    /// does not keep the others from it.
    async fn dismiss(&mut self, agents: Vec<String>) -> Result<(), RunError> {
        let mut left = Vec::new();
        let starting = self.kept.starting.as_ref();

        if let Some(agent) = starting
            .map(|starting| starting.agent.clone())
            .filter(|agent| agents.contains(agent))
        {
            match self.settle().await {
                Ok(()) => {}
                Err(RunError::Stop(stays)) => left.extend(stays),
                Err(RunError::Runner(error)) => left.push((agent, error)),
                Err(error) => return Err(error),
            }
        }

        for agent in agents {
            let Some(talk) = self.kept.sessions.get(&agent) else {
                continue;
            };

            match self.runner.host.stop(&talk.session).await {
                Ok(()) => {
                    self.turns.end(&talk.name);
                    self.kept.sessions.remove(&agent);
                }
                Err(error) => left.push((agent, error)),
            }
        }

        match left.is_empty() {
            true => Ok(()),
            false => Err(RunError::Stop(left)),
        }
    }

    /// The last report, when the run did not act on it yet.
    fn unseen(&self) -> Option<Unseen> {
        let journal = self.journal();
        let mut last = journal.entries().iter().rev();

        last.by_ref()
            .take_while(|entry| entry.n > self.kept.seen)
            .find_map(|entry| match &entry.what {
                What::Report { report, answers } => Some(Unseen {
                    n: entry.n,
                    outcome: report.outcome,
                    summary: report.summary.clone(),
                    is_answer: answers.is_some(),
                }),
                _ => None,
            })
    }

    /// The workflow of a run that goes on.
    fn loaded(&self) -> &Loaded {
        let loaded = self.loaded.as_ref();

        loaded.expect(
            "only a run that is over and a ticket have no workflow, and it is read again before they go on",
        )
    }

    fn current(&self) -> &State {
        &self.loaded().workflow.states[&self.kept.state]
    }

    /// The task of the state, and the name of its agent. None when no agent does it.
    fn task(&self) -> Result<(String, String), RunError> {
        // The state of a run that is over may be gone from its workflow, or its workflow with it.
        let workflow = self.loaded.as_ref().ok().map(|loaded| &loaded.workflow);
        let state = workflow.and_then(|workflow| workflow.states.get(&self.kept.state));
        let (Some(workflow), Some(task)) = (workflow, state.and_then(|state| state.task.as_ref()))
        else {
            return Err(self.not_now("it is over"));
        };

        let Some(agent) = &workflow.tasks[task].agent else {
            return Err(self.not_now("no agent does its task"));
        };

        Ok((task.clone(), agent.clone()))
    }

    /// The task under way, and the name of its agent: the task that the agent of the task of the state asked, until its
    /// answer, else the task of the state. The journal tells it, up to the last report that the run acted on: until the run
    /// acts on a report, its agent has the run.
    fn floor(&self) -> Result<(String, String), RunError> {
        let of_state = self.task()?;
        let journal = self.journal();
        let entries = journal.entries();
        let acted = usize::try_from(self.kept.seen).map_or(0, |seen| seen.min(entries.len()));
        let Some((to, _)) = asked(&entries[..acted]) else {
            return Ok(of_state);
        };
        let workflow = &self.loaded().workflow;

        // A workflow read again may no longer have the task: the one of the state goes on.
        Ok(workflow
            .tasks
            .get(to)
            .and_then(|task| Some((to.to_owned(), task.agent.clone()?)))
            .unwrap_or(of_state))
    }

    /// Whether an agent is at work, or waits for an answer.
    fn has_agent(&self) -> bool {
        matches!(self.kept.status, Status::Working | Status::Asking)
    }

    /// Whether the run waits for a report.
    fn is_waiting(&self) -> bool {
        self.has_agent() && self.unseen().is_none()
    }

    /// Refuses when no agent has the task of the state, or its report is there already. The agent of a paused run may be
    /// there.
    fn refuse_unless_waiting(&self, why: &str) -> Result<(), RunError> {
        let has_task = !self.is_over() && self.conversation().is_some();

        match has_task && self.unseen().is_none() {
            true => Ok(()),
            false => Err(self.not_now(why)),
        }
    }

    pub(crate) fn not_now(&self, why: &str) -> RunError {
        RunError::NotNow(format!("the run is {}: {why}", self.kept.status))
    }

    async fn pause(&mut self, why: String) -> Result<(), RunError> {
        self.set(Status::Paused { why }).await
    }

    async fn set(&mut self, status: Status) -> Result<(), RunError> {
        self.kept.put(status);
        self.tell();
        self.save().await
    }

    /// The task under way and its agent, as [`Run::floor`] gives them, while an agent has the run.
    fn under_way(&self) -> Option<(String, String)> {
        self.floor().ok().filter(|_| self.has_agent())
    }

    /// Tells who is at work.
    fn tell(&self) {
        let session = self
            .under_way()
            .and_then(|(_, agent)| Some(self.kept.sessions.get(&agent)?.session.clone()));

        self.at_work.send_replace(session);
    }

    /// The agents that have a conversation, and the one of the start under way, which may have left one.
    fn agents(&self) -> Vec<String> {
        let mut agents: Vec<String> = self.kept.sessions.keys().cloned().collect();
        let starting = self.kept.starting.as_ref();

        if let Some(starting) = starting.filter(|starting| !agents.contains(&starting.agent)) {
            agents.push(starting.agent.clone());
        }

        agents
    }

    /// Writes what is kept, held as [`Run::hold_in_file`] says while a start or an answer is under way.
    async fn save(&self) -> Result<(), RunError> {
        let file = self.folder.join(KEPT);
        let held = self.holding.as_ref().map(|holding| {
            let mut held = self.kept.clone();

            held.given = holding.given;
            held.put(Status::Paused {
                why: holding.why.clone(),
            });
            held
        });
        let text = serde_json::to_vec_pretty(held.as_ref().unwrap_or(&self.kept))
            .map_err(|error| in_file(&file)(error.into()))?;

        let replaced = replace(&file, text).await;

        self.changed();
        replaced.map_err(in_file(&file))
    }

    async fn push(&self, from: String, what: What) -> Result<(), RunError> {
        let journal = Arc::clone(&self.journal);
        let pushed = blocking(move || lock(&journal).push(from, what).map(drop)).await;

        self.changed();
        pushed.map_err(in_file(&self.folder))
    }

    /// Tells that the run changed, after a write, whether it went well or not, or a change of its status in memory only:
    /// what is read then is what flow has. Its view is kept first, so that who reads it once told reads the new one. With
    /// nobody to read it, nobody needs it.
    fn changed(&self) {
        let Some(told) = &self.told else {
            return;
        };
        let view = self.shown(&told.name);

        *lock(&told.view) = view;
        *lock(&told.talks) = self.talks();

        let _ = told.changes.send(Change::Run {
            name: told.name.clone(),
        });
    }

    fn journal(&self) -> MutexGuard<'_, Journal> {
        lock(&self.journal)
    }
}

/// What an agent reads when it stopped with no report of `task`.
fn reminder(task: &str) -> String {
    format!(
        "You stopped, and flow has no report of what its last message asked you. If it is done, report it now with \
         `task_report`, with {task:?} as its `task`. Else go on, or report `needs_decision` to ask the maintainer."
    )
}

/// The end of the run kept in `folder`, which was over and that flow could not read: removes the worktree that flow made
/// for it, as its file tells, without force. Nothing else of the run is read.
///
/// # Errors
///
/// When its file does not tell its worktree, or the worktree stays.
pub(crate) async fn clean_unread<S: SourceControl>(
    source: &S,
    folder: &Path,
) -> Result<(), RunError> {
    let file = folder.join(KEPT);
    let text = tokio::fs::read(&file).await.map_err(in_file(&file))?;
    let kept: serde_json::Value =
        serde_json::from_slice(&text).map_err(|error| in_file(&file)(error.into()))?;
    let is_given = !kept["opening"]["worktree"].is_null();

    match kept["worktree"].as_str() {
        Some(made) if !is_given => remove_made(source, Path::new(made)).await,
        _ => Ok(()),
    }
}

/// Removes `made`, a worktree that flow made, without force, unless it is gone already.
async fn remove_made<S: SourceControl>(source: &S, made: &Path) -> Result<(), RunError> {
    if !tokio::fs::try_exists(made).await.map_err(in_file(made))? {
        return Ok(());
    }

    let removed = source.remove_worktree(made).await;

    removed.map_err(|error| {
        RunError::NotNow(format!("its worktree {} stays: {error}", made.display()))
    })
}

/// Whether the run kept in `folder` was over, when its file still tells it.
pub(crate) async fn was_over(folder: &Path) -> bool {
    #[derive(Deserialize)]
    struct Last {
        status: Status,
    }

    let text = tokio::fs::read(folder.join(KEPT)).await;
    let last = text
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok());

    last.is_some_and(|Last { status }| matches!(status, Status::Ended | Status::Stopped))
}

/// `opening`, with its worktree as a path from the root.
///
/// # Errors
///
/// When its worktree has no branch.
async fn on_a_branch(mut opening: Opening) -> Result<Opening, RunError> {
    if let Some(worktree) = &mut opening.worktree {
        *worktree = absolute(worktree)?;
        git::branch(worktree).await?;
    }

    Ok(opening)
}

/// The workflow `name`, from the folder `workflows`.
async fn load(workflows: &Path, name: &str) -> Result<Loaded, RunError> {
    let missing = RunError::NotNow(format!("{name:?} names no workflow"));
    let (folder, name) = (workflows.to_owned(), name.to_owned());
    let found = blocking(move || workflow::find(&folder, &name)).await;

    found
        .map_err(in_file(workflows))?
        .ok_or(missing)?
        .map_err(RunError::Workflow)
}

/// Makes a folder that was never there in `parent`, named `name` or close to it, and gives its name.
pub(crate) async fn new_folder(parent: &Path, name: &str) -> Result<(String, PathBuf), RunError> {
    new_folder_but(parent, name, None, None).await
}

/// [`new_folder`], with a name that `other` has no folder of either, except `leaving`: the folder of `other` that goes
/// to `parent`, and so is no other.
pub(crate) async fn new_folder_but(
    parent: &Path,
    name: &str,
    other: Option<&Path>,
    leaving: Option<&str>,
) -> Result<(String, PathBuf), RunError> {
    let mut free = name.to_owned();
    let mut tries = 1;

    tokio::fs::create_dir_all(parent)
        .await
        .map_err(in_file(parent))?;

    loop {
        let folder = parent.join(&free);
        let is_other = match other {
            Some(_) if leaving == Some(free.as_str()) => false,
            Some(other) => {
                let other = other.join(&free);

                tokio::fs::try_exists(&other)
                    .await
                    .map_err(in_file(&other))?
            }
            None => false,
        };
        let made = match is_other {
            true => Err(io::Error::from(io::ErrorKind::AlreadyExists)),
            false => tokio::fs::create_dir(&folder).await,
        };

        match made {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                tries += 1;
                free = format!("{name}-{tries}");
            }
            created => {
                created.map_err(in_file(&folder))?;

                return Ok((free, folder));
            }
        }
    }
}

/// The file of the journal, in the folder of a run.
pub(crate) const JOURNAL: &str = "journal.jsonl";

async fn open_journal(folder: &Path) -> Result<Arc<Mutex<Journal>>, RunError> {
    let file = folder.join(JOURNAL);
    let path = file.clone();
    let journal = blocking(move || Journal::open(&path)).await;

    Ok(Arc::new(Mutex::new(journal.map_err(in_file(&file))?)))
}

/// The path of `file` from the root: an agent works in another folder than flow.
pub(crate) fn absolute(file: &Path) -> Result<PathBuf, RunError> {
    std::path::absolute(file).map_err(in_file(file))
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

/// Writes `text` in `file`, whole or not at all, even when the machine stops.
pub(crate) async fn replace(file: &Path, text: Vec<u8>) -> io::Result<()> {
    let (file, new) = (file.to_owned(), file.with_added_extension("new"));

    blocking(move || {
        let mut written = File::create(&new)?;

        written.write_all(&text)?;
        written.sync_all()?;
        fs::rename(&new, &file)?;
        File::open(file.parent().unwrap_or(Path::new(".")))?.sync_all()
    })
    .await
}

/// The result of `work`, which blocks on the disk.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(work).await?
}

/// The journal of a run, or its view: nothing panics while it holds one.
pub(crate) fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared
        .lock()
        .expect("nothing panics while it holds the journal or the view of a run")
}

/// Names the file of an error.
pub(crate) fn in_file(file: &Path) -> impl Fn(io::Error) -> RunError {
    let file = file.to_owned();

    move |error| RunError::File(file.clone(), error)
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotNow(why) | Self::Git(why) => f.write_str(why),
            Self::Report(refused) => refused.fmt(f),
            Self::Workflow(error) => error.fmt(f),
            Self::Broken(runs) => {
                for (name, error) in runs {
                    writeln!(f, "the run {name} cannot be opened: {error}")?;
                }

                f.write_str("mend each one, or move its folder away")
            }
            Self::Runner(error) => error.fmt(f),
            Self::Source(error) => error.fmt(f),
            Self::Stop(left) => {
                let left = left.iter();
                let left: Vec<_> = left
                    .map(|(agent, error)| format!("{agent} cannot be stopped: {error}"))
                    .collect();

                f.write_str(&left.join(", "))
            }
            Self::Value(error) => error.fmt(f),
            Self::File(file, error) => write!(f, "{}: {error}", file.display()),
            Self::NoConversation(id) => write!(f, "the run began no conversation {id}"),
        }
    }
}

impl From<GitError> for RunError {
    fn from(GitError(why): GitError) -> Self {
        Self::Git(why)
    }
}

impl Error for RunError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NotNow(_) | Self::Git(_) | Self::NoConversation(_) => None,
            Self::Report(refused) => Some(refused),
            Self::Workflow(error) => Some(error),
            Self::Broken(runs) => runs.first().map(|(_, error)| error as _),
            Self::Runner(error) => Some(error),
            Self::Source(error) => Some(error),
            Self::Stop(left) => left.first().map(|(_, error)| error as _),
            Self::Value(error) => Some(error),
            Self::File(_, error) => Some(error),
        }
    }
}
