//! What a run does at a state whose task has no agent: flow shares the work, opens its pull request, and waits there
//! until it is merged, closed or red. Nobody tells flow: it looks, again and again.

use std::time::{Duration, SystemTime};

use flow_api::{Outcome, Report, Status};
use tokio::time::Instant;

use super::{Run, RunError};
use crate::forge::{Forge, ForgeError, PullStatus};
use crate::git;
use crate::journal::{FLOW, What};
use crate::runner::Runner;
use crate::source_control::{SourceControl, SourceError};

/// The time between two looks while the checks are not over.
const WAITING: Duration = Duration::from_secs(60);

/// The time between two looks while the user has to merge.
const READY: Duration = Duration::from_secs(5 * 60);

/// How long a check has to come after a push. After it, the repository has none.
const NO_CHECK: Duration = Duration::from_secs(5 * 60);

/// How long flow tries again with no answer before it tells the user, such as when it has not the rights to push.
const SILENCE: Duration = Duration::from_secs(60 * 60);

/// What shares the work of a run, where its pull request is, and what this process did since the run came to its state.
#[derive(Debug)]
pub(super) struct Publishing<S, F> {
    source: S,
    forge: F,
    stay: Stay,
}

/// What this process did since the run came to its state, or since flow started again.
#[derive(Debug)]
struct Stay {
    /// Whether the pull request has its text.
    is_published: bool,
    /// When something was last pushed, or else when the stay began.
    pushed: Instant,
    /// When a look last had every answer, or else when the stay began.
    answered: Instant,
    /// When the last look ended.
    looked: Option<Instant>,
}

/// What a look found.
enum Found {
    /// The checks are not over.
    Waiting,
    /// The pull request at this link can be merged.
    Ready(String),
    /// The task is over, with its outcome and the summary of its report.
    Over(Outcome, String),
    /// The pull request was closed.
    Closed,
}

/// Why a look found nothing.
enum Halt {
    /// There was no answer: the next look tries again.
    NoAnswer(String),
    /// Nothing goes on until the user acts.
    Stuck(String),
}

impl<S, F> Publishing<S, F> {
    pub(super) fn new(source: S, forge: F) -> Self {
        Self {
            source,
            forge,
            stay: Stay::new(),
        }
    }
}

impl Stay {
    fn new() -> Self {
        let now = Instant::now();

        Self {
            is_published: false,
            pushed: now,
            answered: now,
            looked: None,
        }
    }
}

impl<R: Runner, S: SourceControl, F: Forge> Run<R, S, F> {
    /// The task of the state, when no agent does it.
    pub(super) fn published(&self) -> Option<&str> {
        let workflow = &self.loaded.as_ref().ok()?.workflow;
        let task = workflow.states.get(&self.kept.state)?.task.as_deref()?;

        workflow.is_published(task).then_some(task)
    }

    /// Whether flow looks at the pull request of the run.
    pub(super) fn is_publishing(&self) -> bool {
        matches!(self.kept.status, Status::Waiting | Status::Ready { .. })
    }

    /// Begins a stay at a state whose task has no agent. The first look does the rest: whoever has the run need not wait
    /// for it.
    pub(super) async fn enter_publishing(&mut self) -> Result<(), RunError> {
        self.publishing.stay = Stay::new();
        self.reminders = 0;
        self.looks = 0;
        self.kept.given = false;

        if let Err(error) = self.settle_in().await {
            return self.pause(error.to_string()).await;
        }

        // The run may have been waiting already, at another state.
        self.kept.since = Some(SystemTime::now());
        self.set(Status::Waiting).await
    }

    /// When flow must look at the pull request of the run again, `None` when there is nothing to look at.
    pub(crate) fn next_look(&self) -> Option<Instant> {
        let between = match self.kept.status {
            Status::Waiting => WAITING,
            Status::Ready { .. } => READY,
            _ => return None,
        };

        Some(match self.publishing.stay.looked {
            Some(looked) => looked + between,
            None => Instant::now(),
        })
    }

    /// Looks where the pull request is, and has the run go on from there.
    ///
    /// # Errors
    ///
    /// When a file of the run cannot be written, or an agent cannot be stopped once the pull request is closed.
    pub(super) async fn look_at_publishing(&mut self) -> Result<(), RunError> {
        // The report is there, and the run could not go on from it.
        if self.unseen().is_some() {
            return self.advance().await;
        }

        let Some(task) = self.published().map(str::to_owned) else {
            return self.pause(self.changed_hands()).await;
        };
        let found = self.find_publishing(&task).await;
        let now = Instant::now();

        // Before what comes next, which may be another stay.
        self.publishing.stay.looked = Some(now);

        match found {
            Ok(found) => {
                self.publishing.stay.answered = now;
                self.act_on(task, found).await
            }
            Err(Halt::Stuck(why)) => self.pause(why).await,
            Err(Halt::NoAnswer(why)) => {
                tracing::warn!("{}: no answer: {why}", self.name());

                match now - self.publishing.stay.answered >= SILENCE {
                    true => self.pause(format!("no answer for an hour: {why}")).await,
                    false => Ok(()),
                }
            }
        }
    }

    /// Where the pull request is, once the work is on the last state of its base, and published.
    async fn find_publishing(&mut self, task: &str) -> Result<Found, Halt> {
        // First, as the user may have merged it while flow was not there: nothing of a branch merged is to push.
        let status = match &self.kept.link {
            Some(link) => Some(self.publishing.forge.status(link).await?),
            None => None,
        };

        match (&status, &self.kept.link) {
            (Some(PullStatus::Merged), Some(link)) => {
                return Ok(Found::Over(Outcome::Done, format!("It is merged: {link}")));
            }
            (Some(PullStatus::Closed), _) => return Ok(Found::Closed),
            _ => {}
        }

        self.check_worktree().await?;

        let source = &self.publishing.source;
        let branch = match source.bring_up_to_date(self.desk()?).await {
            Ok(branch) => branch,
            Err(SourceError::Refused(why)) => return Ok(Found::Over(Outcome::Failed, why)),
            Err(SourceError::NoAnswer(why)) => return Err(Halt::NoAnswer(why)),
        };
        let mut is_new = branch.pushed;

        if branch.pushed {
            self.publishing.stay.pushed = Instant::now();
        }

        if !self.publishing.stay.is_published {
            let (title, description) = self.text(task).await?;
            let forge = &self.publishing.forge;
            let link = forge.publish(&branch, &title, &description).await?;

            self.publishing.stay.is_published = true;

            if self.kept.link.as_ref() != Some(&link) {
                is_new = true;
                self.kept.link = Some(link);
                self.save().await?;
            }
        }

        // The status was read before, and the forge takes a while to see what is new: the next look reads it.
        let (Some(status), Some(link), false) = (status, &self.kept.link, is_new) else {
            return Ok(Found::Waiting);
        };

        let has_no_check = matches!(self.kept.status, Status::Ready { .. })
            || self.publishing.stay.pushed.elapsed() >= NO_CHECK;

        Ok(match status {
            PullStatus::Red(why) => Found::Over(Outcome::Failed, why),
            PullStatus::Ready => Found::Ready(link.clone()),
            PullStatus::NoCheck if has_no_check => Found::Ready(link.clone()),
            _ => Found::Waiting,
        })
    }

    /// Why a run is paused when its workflow, read again, gives to an agent the task that flow did, or the contrary.
    pub(super) fn changed_hands(&self) -> String {
        format!(
            "the workflow changed who does the task of {}: restart it",
            self.kept.state
        )
    }

    /// The title and the description of the pull request: the first line of the text of `task`, and the rest.
    async fn text(&self, task: &str) -> Result<(String, String), Halt> {
        // Nothing is written there: no agent does the task.
        let text = self.fill(task, &self.folder.join("scratch"), true).await?;
        let (title, description) = text.split_once('\n').unwrap_or((&text, ""));
        let title = title.trim();

        if title.is_empty() {
            return Err(Halt::Stuck(format!(
                "the text of {task} has no title: its first line is empty"
            )));
        }

        Ok((title.to_owned(), description.trim().to_owned()))
    }

    async fn act_on(&mut self, task: String, found: Found) -> Result<(), RunError> {
        let status = match found {
            Found::Waiting => Status::Waiting,
            Found::Ready(link) => Status::Ready { link },
            Found::Over(outcome, summary) => {
                return self.end_publishing(task, outcome, summary).await;
            }
            Found::Closed => return self.stop().await,
        };

        match self.kept.status == status {
            true => Ok(()),
            false => self.set(status).await,
        }
    }

    /// Writes the report of `task`, which flow does itself, and goes on from it.
    async fn end_publishing(
        &mut self,
        task: String,
        outcome: Outcome,
        summary: String,
    ) -> Result<(), RunError> {
        let head = match self.desk() {
            Ok(worktree) => git::head(worktree).await.map_err(RunError::from),
            Err(error) => Err(error),
        };
        // The user may remove the worktree once they merged: the work is merged all the same.
        let head = head.unwrap_or_else(|error| {
            tracing::warn!("{}: {error}", self.name());
            String::new()
        });
        let report = Report {
            task,
            outcome,
            head,
            summary,
            points: Vec::new(),
        };
        let answers = None;

        self.push(FLOW.to_owned(), What::Report { report, answers })
            .await?;
        self.advance().await
    }
}

impl From<ForgeError> for Halt {
    fn from(error: ForgeError) -> Self {
        match error {
            ForgeError::Refused(why) => Self::Stuck(why),
            ForgeError::NoAnswer(why) => Self::NoAnswer(why),
        }
    }
}

impl From<RunError> for Halt {
    fn from(error: RunError) -> Self {
        Self::Stuck(error.to_string())
    }
}
