//! Every run that flow knows, each in its folder.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime};

use flow_api::{
    Change, Changes, Conversation, ConversationPart, Entry, Parallel, Place, RunDetail, Ticket,
    WorkflowDetail, WorkflowSummary,
};
use serde::Deserialize;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{Mutex as AsyncMutex, Notify, OwnedMutexGuard, broadcast, watch};
use uuid::Uuid;

use crate::changes::ChangesError;
use crate::conversation::{Following, Reading, Voices};
use crate::forge::{Forge, Forges};
use crate::journal::{self, Journal};
use crate::news::News;
use crate::run::{
    JOURNAL, KEPT, Opening, Run, RunError, Shown, Status, Talks, absolute, blocking, clean_unread,
    in_file, lock, new_folder_but, replace, was_over,
};
use crate::runner::{Harness, Host, Runner};
use crate::source_control::SourceControl;
use crate::tickets::{TicketEdit, Tickets};
use crate::turns::{Turn, Turns};
use crate::workflow;

/// The runs of a folder, by name. A run is named after its folder.
#[derive(Debug)]
pub struct Runs<H: Host, S, F = Forges> {
    runner: Runner<H>,
    /// What makes the worktrees, and does the tasks with no agent, with `forge`.
    source: S,
    forge: F,
    workflows: PathBuf,
    folder: PathBuf,
    runs: Mutex<BTreeMap<String, Shared<H, S, F>>>,
    /// One run is put in the queue at a time, so that two never have one worktree. Who writes the `tickets` holds it
    /// too, so that they are written one at a time.
    queuing: AsyncMutex<()>,
    /// One run leaves the queue at a time, so that two never take one place.
    launching: AsyncMutex<()>,
    /// Tells that a place may be free, or a run in the queue.
    moved: Arc<Notify>,
    places: AsyncMutex<Places>,
    /// Whether flow stops: no run leaves the queue any more.
    closes: AtomicBool,
    news: UnboundedSender<News>,
    /// What each run of the list keeps apart from its lock, by its name: it enters and leaves with the run.
    apart: Mutex<BTreeMap<String, Apart>>,
    /// The runs that were over and that flow could not read: the maintainer can still clean them.
    unread: Mutex<BTreeSet<String>>,
    /// The tickets, as their file has them, for short reads. Only [`Runs::keep_tickets`] changes them, and its caller
    /// holds `queuing`.
    tickets: Mutex<Tickets>,
    /// Where each change is told, once it is written: a run tells its own.
    changes: broadcast::Sender<Change>,
}

type Shared<H, S, F> = Arc<AsyncMutex<Run<H, S, F>>>;

/// A run that one caller has alone, until it drops it.
pub type Held<H, S, F = Forges> = OwnedMutexGuard<Run<H, S, F>>;

/// The hold of `queuing`, which who writes the tickets shows.
type Queuing<'a> = tokio::sync::MutexGuard<'a, ()>;

/// What a run shares out of its lock, for a caller that must not wait for who has the run: a run that sends a prompt
/// holds it while it waits for the turn of the agent to end, up to a while. An agent that read its journal during its
/// turn would keep that turn from ending, and the user who reads the runs would wait for it.
#[derive(Debug, Clone)]
struct Apart {
    /// The turns of its agents, which end while the run waits.
    turns: Turns,
    /// Its journal, which its agents read during their turn.
    journal: Arc<Mutex<Journal>>,
    /// Its view, which the run keeps as it is.
    view: Arc<Mutex<Shown>>,
    /// Its conversations, which the run keeps as they are: a read of one must not wait for the turn of an agent, nor
    /// keep a start from going on.
    talks: Arc<Mutex<Talks>>,
    /// The words that it sends to an agent, until its journal holds them.
    saying: Arc<Mutex<Vec<String>>>,
}

impl Apart {
    fn of<H: Host, S: SourceControl, F: Forge>(
        run: &Run<H, S, F>,
        (view, talks): (Arc<Mutex<Shown>>, Arc<Mutex<Talks>>),
    ) -> Self {
        Self {
            turns: run.turns(),
            journal: run.shared_journal(),
            view,
            talks,
            saying: run.saying(),
        }
    }
}

/// How many runs work at once.
#[derive(Debug)]
struct Places {
    default: u32,
    /// What the maintainer wants instead.
    wanted: Option<u32>,
}

impl Places {
    fn parallel(&self) -> Parallel {
        Parallel {
            count: self.wanted.unwrap_or(self.default),
            default: self.default,
        }
    }
}

/// The file of [`Places::wanted`], in the folder of the runs.
const WANTED: &str = "parallel";

/// The file of the [`Tickets`], in the folder of the runs.
const TICKETS: &str = "tickets.json";

/// The folder of the runs that the maintainer cleaned, in the folder of the runs. It holds no run of flow.
const CLEANED: &str = "cleaned";

/// A run that went wrong, by its name, and why.
pub type Failure = (String, RunError);

/// How many changes wait for a reader that is late, before it loses the first ones: it then reads everything again.
const CHANGES: usize = 256;

/// The time before flow looks again at an agent, when the runner could not tell how it is, or not for sure.
const AGAIN: Duration = Duration::from_secs(60);

impl<H: Host, S: SourceControl> Runs<H, S> {
    /// [`Runs::open_with`], with the forges that flow knows, and the token of none.
    ///
    /// # Errors
    ///
    /// As [`Runs::open_with`].
    pub async fn open(
        runner: Runner<H>,
        source: S,
        workflows: &Path,
        folder: &Path,
        news: UnboundedSender<News>,
        parallel: u32,
    ) -> Result<(Self, Vec<Failure>), RunError> {
        let forges = Forges::default();

        Self::open_with(runner, source, forges, workflows, folder, news, parallel).await
    }
}

impl<H: Host, S: SourceControl, F: Forge> Runs<H, S, F> {
    /// Opens each run of `folder`, which is created when it is not there, with the workflows of the folder `workflows`.
    /// Each one then goes on alone, and tells its news to `news`. `parallel` runs work at once, unless the maintainer wanted
    /// another number. `source` makes the worktrees, and does the tasks with no agent, with `forge`. A run that is over
    /// and cannot be opened is left out, and given with the reason.
    ///
    /// # Errors
    ///
    /// When `folder` cannot be created or read, or a run that is not over cannot be opened: its agent may still be at
    /// work, and flow would not know it. Or when the file of the tickets is wrong: one to sort would start.
    pub async fn open_with(
        runner: Runner<H>,
        source: S,
        forge: F,
        workflows: &Path,
        folder: &Path,
        news: UnboundedSender<News>,
        parallel: u32,
    ) -> Result<(Self, Vec<Failure>), RunError> {
        let (workflows, folder) = (absolute(workflows)?, absolute(folder)?);
        let mut opened = Vec::new();
        let mut broken = Vec::new();
        let mut left_out = Vec::new();

        for name in names(&folder).await.map_err(in_file(&folder))? {
            let folder = folder.join(&name);

            let run = Run::open_with(
                runner.clone(),
                source.clone(),
                forge.clone(),
                &workflows,
                folder.clone(),
            );

            match run.await {
                Ok(run) => opened.push((name, run)),
                Err(error) if was_over(&folder).await => left_out.push((name, error)),
                Err(error) => broken.push((name, error)),
            }
        }

        if !broken.is_empty() {
            return Err(RunError::Broken(broken));
        }

        let places = Places {
            default: parallel,
            wanted: wanted(&folder.join(WANTED)).await?,
        };
        let mut tickets = Tickets::load(&folder.join(TICKETS)).await?;

        // flow stopped before it made the run of a ticket, or after it cleaned it.
        tickets.forget_gone(|name| opened.iter().any(|(opened, _)| opened == name));

        let runs = Self {
            runner,
            source,
            forge,
            workflows,
            folder,
            runs: Mutex::default(),
            queuing: AsyncMutex::default(),
            launching: AsyncMutex::default(),
            moved: Arc::default(),
            places: AsyncMutex::new(places),
            closes: AtomicBool::new(false),
            news,
            apart: Mutex::default(),
            unread: Mutex::new(left_out.iter().map(|(name, _)| name.clone()).collect()),
            tickets: Mutex::new(tickets),
            changes: broadcast::channel(CHANGES).0,
        };

        for (name, mut run) in opened {
            let (at_work, told) = (run.at_work(), mark(&run));

            let shown = run.tell_changes(runs.changes.clone(), name.clone());

            runs.map_apart()
                .insert(name.clone(), Apart::of(&run, shown));

            let run = Arc::new(AsyncMutex::new(run));

            runs.watch(&name, &run, at_work, told);
            runs.map().insert(name, run);
        }

        Ok((runs, left_out))
    }

    /// Puts a run in the queue, and gives it with its name: [`Runs::serve`] starts it, once the caller has dropped it.
    ///
    /// # Errors
    ///
    /// When another run works in the same worktree, or the run cannot be made.
    pub async fn queue(&self, opening: Opening) -> Result<(String, Held<H, S, F>), RunError> {
        let queuing = self.queuing.lock().await;

        self.make(&queuing, opening, None).await
    }

    /// Adds a ticket, to sort: a run that flow keeps, and does not start before the user allows it and the work of each
    /// run that `after` names is merged. Gives it.
    ///
    /// # Errors
    ///
    /// As [`Runs::queue`], or when a name of `after` is no run that flow knows, cleaned or not.
    pub async fn add_ticket(
        &self,
        opening: Opening,
        after: Vec<String>,
    ) -> Result<Ticket, RunError> {
        let queuing = self.queuing.lock().await;

        self.refuse_unknown(&after).await?;

        let (name, _held) = self.make(&queuing, opening, Some(&after)).await?;

        Ok(self.ticket(&name))
    }

    /// Changes the ticket `name` as `edit` says, and gives it as it is then. Its name stays, whatever it works on. The one
    /// way to change a ticket, and it has the run alone until the end: a launch of the same ticket comes before it, and
    /// the run is refused as started, or after it, and sees all of it. `None` when there is no such run.
    ///
    /// Its workflow is read again when `edit` gives what it works on, or lets it start, and not for the rest.
    ///
    /// # Errors
    ///
    /// When the run is no ticket any more, `edit` names a run that flow does not know, or a place before what is no
    /// other ticket, the ticket would wait for itself, another run has its worktree, its workflow is wrong, or the user
    /// sent it to a state that it would lose: nothing changes then. Or when a file cannot be written: the ticket is then
    /// as it was, or to sort with a part of `edit`, and starts only once the user lets it again.
    pub async fn change_ticket(
        &self,
        name: &str,
        edit: TicketEdit,
    ) -> Option<Result<Ticket, RunError>> {
        let queuing = self.queuing.lock().await;
        let mut run = self.run(name).await?;
        let changed = async {
            run.refuse_unless_ticket()?;

            let tickets = self.edited(name, &edit).await?;

            if let Some(opening) = &edit.opening
                && let Some(worktree) = &opening.worktree
            {
                self.refuse_taken(worktree, Some(name)).await?;
            }

            let prepared = match edit.opening.is_some() || edit.to_sort == Some(false) {
                true => Some(run.prepare(edit.opening).await?),
                false => None,
            };
            let written = async {
                // Two files, and flow may stop between them, or fail to write one. The ticket is to sort meanwhile, so
                // that it never starts with a part of the change.
                if let Some(prepared) = prepared {
                    let held = self.change_tickets(&queuing, |tickets| {
                        tickets.set_to_sort(name, true);
                        Ok(())
                    });

                    held.await?;
                    run.change(prepared).await?;
                }

                self.keep_tickets(&queuing, tickets).await
            };
            let written = written.await;

            // Once the tickets are in place, as the run told its own change before. And after a failure too, as the
            // first file may be written.
            self.changed(name);
            self.moved.notify_one();
            written?;
            Ok(self.ticket(name))
        };

        Some(changed.await)
    }

    /// The ticket `name`, whose run the caller holds, so that it has not started.
    fn ticket(&self, name: &str) -> Ticket {
        let (apart, tickets) = (self.map_apart(), self.kept_tickets());
        let ticket = ticket_of(&lock(&apart[name].view), &tickets);

        ticket.expect("a ticket is one until it starts, and its run is held")
    }

    /// The tickets once the ticket `name` is changed as `edit` says, which are not kept yet.
    async fn edited(&self, name: &str, edit: &TicketEdit) -> Result<Tickets, RunError> {
        // One that it has already may be known no more: merged, then its folder removed by hand.
        let had = self.kept_tickets().after(name).to_vec();
        let mut new = edit.after.clone().unwrap_or_default();

        new.retain(|name| !had.contains(name));
        self.refuse_unknown(&new).await?;

        let apart = self.map_apart();
        let mut tickets = self.kept_tickets().clone();

        if let Some(to_sort) = edit.to_sort {
            tickets.set_to_sort(name, to_sort);
        }

        if let Some(after) = &edit.after {
            tickets.set_after(name, after)?;
        }

        if let Some(place) = &edit.place {
            if let Place::Before(other) = place {
                let is_ticket = |apart: &Apart| lock(&apart.view).ticket.is_some();

                if other == name || !apart.get(other).is_some_and(is_ticket) {
                    return Err(RunError::NotNow(format!(
                        "{other:?} is no other ticket to go before"
                    )));
                }
            }

            let mut runs: Vec<String> = apart.keys().cloned().collect();

            runs.sort_by_key(|name| tickets.rank(name, lock(&apart[name].view).queued));
            tickets.put(name, place, runs);
        }

        Ok(tickets)
    }

    /// Refuses a name that is no run that flow knows.
    async fn refuse_unknown(&self, names: &[String]) -> Result<(), RunError> {
        for name in names {
            if !self.is_known(name).await? {
                return Err(RunError::NotNow(format!("flow has no run {name:?}")));
            }
        }

        Ok(())
    }

    /// Makes a run: a ticket to sort that waits for the runs `after`, or else one that the user lets start at once.
    async fn make(
        &self,
        queuing: &Queuing<'_>,
        mut opening: Opening,
        after: Option<&[String]>,
    ) -> Result<(String, Held<H, S, F>), RunError> {
        if let Some(worktree) = &mut opening.worktree {
            *worktree = absolute(worktree)?;
            self.refuse_taken(worktree, None).await?;
        }

        // Never the name of a run that was cleaned: its branch, which is the name, may still be there.
        let cleaned = self.folder.join(CLEANED);
        let (name, folder) =
            new_folder_but(&self.folder, &name_of(&opening), Some(&cleaned), None).await?;
        let before = self.kept_tickets().clone();
        let created = async {
            // Before the run is there: a stop of flow between the two must not leave one that starts without the user.
            self.change_tickets(queuing, |tickets| tickets.add(&name, after))
                .await?;

            Run::create_with(
                self.runner.clone(),
                self.source.clone(),
                self.forge.clone(),
                &self.workflows,
                folder.clone(),
                opening,
            )
            .await
        };
        let mut run = match created.await {
            Ok(run) => run,
            Err(error) => {
                // It is empty when nothing of the run was written. Else the run may be there at the next start of flow,
                // and must still be to sort. The error to tell is the first one.
                if tokio::fs::remove_dir(&folder).await.is_ok()
                    && let Err(error) = self.keep_tickets(queuing, before).await
                {
                    tracing::error!("{name}: {error}");
                }

                return Err(error);
            }
        };
        let (at_work, told) = (run.at_work(), mark(&run));

        let shown = run.tell_changes(self.changes.clone(), name.clone());

        self.map_apart()
            .insert(name.clone(), Apart::of(&run, shown));

        let shared = Arc::new(AsyncMutex::new(run));
        let held = Arc::clone(&shared).lock_owned().await;

        self.watch(&name, &shared, at_work, told);
        self.map().insert(name.clone(), shared);
        self.changed(&name);
        self.moved.notify_one();
        Ok((name, held))
    }

    /// Makes `change` on the tickets, and gives its result. A change that is refused leaves them as they were.
    async fn change_tickets<T>(
        &self,
        queuing: &Queuing<'_>,
        change: impl FnOnce(&mut Tickets) -> Result<T, RunError>,
    ) -> Result<T, RunError> {
        let mut changed = self.kept_tickets().clone();
        let given = change(&mut changed)?;

        self.keep_tickets(queuing, changed).await?;
        Ok(given)
    }

    /// Has the tickets be `changed`, once they are written: a write that fails leaves them as they were. With no change,
    /// nothing is written.
    async fn keep_tickets(
        &self,
        _queuing: &Queuing<'_>,
        mut changed: Tickets,
    ) -> Result<(), RunError> {
        changed.count_from(&self.kept_tickets());

        if changed != *self.kept_tickets() {
            changed.write(&self.folder.join(TICKETS)).await?;
            *self.kept_tickets() = changed;
        }

        Ok(())
    }

    /// Forgets the ticket `name`, whose run is gone. What goes wrong is only logged: a name with no run is forgotten at
    /// the next start of flow.
    async fn forget_ticket(&self, queuing: &Queuing<'_>, name: &str) {
        let forgotten = self.change_tickets(queuing, |tickets| {
            tickets.forget(name);
            Ok(())
        });

        if let Err(error) = forgotten.await {
            tracing::error!("{name}: {error}");
        }
    }

    /// The names of the runs of the repository and the subject of `opening`, but the run `own`, oldest first: a run of
    /// the list by its name, a cleaned one by its folder in `cleaned/`, as `runs_journal` takes them. It reads their
    /// files, and takes no lock of a run. A run that flow left out at its start is not named, nor one whose file cannot
    /// be read: the names are a help to the prompts, and a new run starts without them. Nor is one that never started,
    /// which did nothing to read.
    async fn earlier(&self, opening: &Opening, own: &str) -> Vec<String> {
        let cleaned = self.folder.join(CLEANED);
        // A run that flow left out at its start is in no list, and `task_journal` would refuse its name.
        let left_out = self.set_unread().clone();
        let mut found = Vec::new();

        for folder in [&self.folder, &cleaned] {
            // `names` makes the folder that it reads, and a launch must not make `cleaned/`.
            let names = match tokio::fs::try_exists(folder).await {
                Ok(true) => names(folder).await.unwrap_or_default(),
                _ => Vec::new(),
            };

            for name in names {
                if *folder == self.folder && (name == own || left_out.contains(&name)) {
                    continue;
                }

                let Ok(bytes) = tokio::fs::read(folder.join(&name).join(KEPT)).await else {
                    continue;
                };
                let Ok(seen) = serde_json::from_slice::<Seen>(&bytes) else {
                    continue;
                };

                // A run that an older flow kept does not say whether it started.
                if seen.started != Some(false)
                    && seen.opening.repo == opening.repo
                    && seen.opening.subject.as_str() == opening.subject.as_str()
                {
                    found.push((seen.queued, name));
                }
            }
        }

        found.sort();
        // A run cleaned between the two looks is in both.
        found.dedup();
        found.into_iter().map(|(_, name)| name).collect()
    }

    /// Refuses `worktree` when a run has it, other than the run `except`, which must not be held.
    async fn refuse_taken(&self, worktree: &Path, except: Option<&str>) -> Result<(), RunError> {
        // A link may give one worktree two paths.
        let real = tokio::fs::canonicalize(worktree)
            .await
            .map_err(in_file(worktree))?;

        for (name, run) in self.all() {
            if except == Some(name.as_str()) {
                continue;
            }

            let run = run.lock().await;
            let Some(other) = run.taken() else {
                continue;
            };
            // A worktree that is gone is not this one.
            let other = tokio::fs::canonicalize(other).await;

            if other.is_ok_and(|other| other == real) {
                return Err(RunError::NotNow(format!(
                    "the run {name} is in this worktree already"
                )));
            }
        }

        Ok(())
    }

    /// Restarts the run `name`, and gives it: at `state` with the maintainer's `words`, as [`Run::restart_at`] does, or
    /// else its task, as [`Run::restart`] does. `None` when there is no such run.
    ///
    /// The new work of a run that ended is not merged, were the one before merged: each ticket that comes after it waits
    /// for it again. So it is the way back from a merge that the user said by mistake.
    ///
    /// # Errors
    ///
    /// When the run cannot do it, `words` come with no state, or the run ended in a worktree of the maintainer that another
    /// run has now.
    pub async fn restart(
        &self,
        name: &str,
        state: Option<&str>,
        words: Option<&str>,
    ) -> Option<Result<Held<H, S, F>, RunError>> {
        // Before the run, as a run put in the queue takes it first, then looks at the others.
        let queuing = self.queuing.lock().await;
        let mut run = self.run(name).await?;
        // Only one that ended takes a worktree back. The others do not keep the queue waiting while they start an agent.
        let queuing = (*run.status() == Status::Ended).then_some(queuing);
        // Before the run goes on: a stop of flow between the two starts nothing that waits for it.
        let merged = match &queuing {
            Some(queuing) if self.kept_tickets().is_merged(name) => {
                let unmerged = self.change_tickets(queuing, |tickets| {
                    tickets.unmerge(name);
                    Ok(())
                });

                if let Err(error) = unmerged.await {
                    return Some(Err(error));
                }

                Some(queuing)
            }
            _ => None,
        };
        let restarted = self.send_on(name, &mut run, state, words).await;

        if let Some(queuing) = merged {
            // The run was refused, and its work is merged as before.
            if *run.status() == Status::Ended {
                let again = self.change_tickets(queuing, |tickets| Ok(tickets.merge(name)));

                if let Err(error) = again.await {
                    tracing::error!("{name}: its work counts as merged no more: {error}");
                }

                self.moved.notify_one();
            }

            self.tell_after(name);
        }

        Some(restarted.map(|()| run))
    }

    /// What [`Runs::restart`] does of `run`, whose name is `name`, once the tickets are as they must be.
    async fn send_on(
        &self,
        name: &str,
        run: &mut Run<H, S, F>,
        state: Option<&str>,
        words: Option<&str>,
    ) -> Result<(), RunError> {
        let Some(state) = state else {
            if words.is_some() {
                let why = "words go with a state: `runs_say` gives them to the agent";

                return Err(RunError::NotNow(why.to_owned()));
            }

            return run.restart().await;
        };

        // flow never removes it, so it is not kept for this run once it ended.
        if *run.status() == Status::Ended
            && let Some(worktree) = &run.opening().worktree
        {
            self.refuse_taken(worktree, Some(name)).await?;
        }

        run.restart_at(state, words.unwrap_or_default()).await?;
        self.moved.notify_one();
        Ok(())
    }

    /// Starts the runs of the queue, each one as soon as there is a place. It never returns.
    pub async fn serve(&self) {
        loop {
            self.launch().await;
            self.moved.notified().await;
        }
    }

    /// Starts the runs of the queue that have a place, the first one in their order first.
    pub async fn launch(&self) {
        let _launching = self.launching.lock().await;

        while let Some((name, run, writes)) = self.next().await {
            let mut run = run.lock().await;
            // One that goes back to the queue keeps those that it had.
            let earlier = match run.is_ticket() {
                true => Some(self.earlier(run.opening(), &name).await),
                false => None,
            };

            // Last, with no wait between them and the launch: what comes before may wait for long, while flow closes or
            // the user takes back what let the run start.
            if self.closes.load(Ordering::Relaxed) {
                return;
            }

            // The tickets changed since the pick, which may not be the right one any more.
            if self.kept_tickets().writes() != writes {
                continue;
            }

            // When the user stopped it meanwhile.
            if *run.status() != Status::Queued {
                continue;
            }

            if let Some(earlier) = earlier {
                run.set_earlier(earlier);
            }

            if let Err(error) = run.launch().await {
                tracing::error!("{name}: {error}");
            }
        }
    }

    /// The first run of the queue in its order, when there is a place for it, and how many times the tickets were written
    /// before the pick. A ticket may not be in the queue yet, as `is_in_queue` says.
    async fn next(&self) -> Option<(String, Shared<H, S, F>, u64)> {
        let writes = self.kept_tickets().writes();
        let mut taken = 0;
        let mut queue = Vec::new();

        for (name, shared) in self.all() {
            // One between two tasks is waited for: it keeps its place.
            let run = shared.lock().await;

            match run.status() {
                // What stops one, such as a limit of the API, may stop each one: the rest of the queue waits with it.
                status if status.takes_place() => taken += 1,
                Status::Queued if self.detail(&name).is_some() => {
                    queue.push((run.queued(), name, Arc::clone(&shared)));
                }
                _ => {}
            }
        }

        let (_, name, run) = {
            let tickets = self.kept_tickets();

            queue
                .into_iter()
                .min_by_key(|(queued, name, _)| tickets.rank(name, *queued))?
        };

        (taken < self.parallel().await.count).then_some((name, run, writes))
    }

    /// The workflows that a run can take, as their files are now, and those that flow refuses.
    ///
    /// # Errors
    ///
    /// When their folder cannot be read.
    pub async fn workflows(&self) -> Result<Vec<WorkflowSummary>, RunError> {
        let folder = self.workflows.clone();
        let workflows = blocking(move || workflow::list(&folder)).await;

        workflows.map_err(in_file(&self.workflows))
    }

    /// The workflow `name`, as its files are now, or `None` when there is none of that name.
    ///
    /// # Errors
    ///
    /// When flow refuses it, with its problems, or its folder cannot be read.
    pub async fn workflow(&self, name: &str) -> Result<Option<WorkflowDetail>, RunError> {
        let (folder, owned) = (self.workflows.clone(), name.to_owned());
        let found = blocking(move || workflow::find(&folder, &owned)).await;
        let Some(loaded) = found.map_err(in_file(&self.workflows))? else {
            return Ok(None);
        };

        Ok(Some(
            loaded.map_err(RunError::Workflow)?.workflow.detail(name),
        ))
    }

    /// How many runs work at once.
    pub async fn parallel(&self) -> Parallel {
        self.places.lock().await.parallel()
    }

    /// Has `wanted` runs work at once, or the number of the settings again. It stops none.
    ///
    /// # Errors
    ///
    /// When it cannot be kept for the next start of flow.
    pub async fn set_parallel(&self, wanted: Option<u32>) -> Result<Parallel, RunError> {
        let file = self.folder.join(WANTED);
        let mut places = self.places.lock().await;
        let kept = match wanted {
            Some(wanted) => replace(&file, wanted.to_string().into_bytes()).await,
            None => match tokio::fs::remove_file(&file).await {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        };

        kept.map_err(in_file(&file))?;
        places.wanted = wanted;

        let _ = self.changes.send(Change::Parallel);

        self.moved.notify_one();
        Ok(places.parallel())
    }

    /// Each change of the runs from now on, once it is written: a reader that reads everything after it subscribed misses
    /// none. One that is late by more changes than flow keeps loses the first ones, and is told so.
    pub fn changes(&self) -> broadcast::Receiver<Change> {
        self.changes.subscribe()
    }

    /// Tells that the run `name` changed. With nobody to read it, nobody needs it.
    fn changed(&self, name: &str) {
        let _ = self.changes.send(Change::Run {
            name: name.to_owned(),
        });
    }

    /// The name of each run, in order.
    pub fn names(&self) -> Vec<String> {
        self.map().keys().cloned().collect()
    }

    /// The view of each run of the list, in order, without the lock of the run, as `Apart` says. A ticket that is not
    /// in the queue yet is left out, and [`Runs::tickets`] gives it.
    pub fn views(&self) -> Vec<flow_api::Run> {
        let (apart, tickets) = (self.map_apart(), self.kept_tickets());

        apart
            .values()
            .filter_map(|apart| Some(listed(&lock(&apart.view), &tickets)?.run.clone()))
            .collect()
    }

    /// The view of the run `name`, `None` when it is not in the list that [`Runs::views`] gives, without the lock of the
    /// run, as `Apart` says.
    pub fn detail(&self, name: &str) -> Option<RunDetail> {
        let (apart, tickets) = (self.map_apart(), self.kept_tickets());
        let view = lock(&apart.get(name)?.view);

        listed(&view, &tickets).cloned()
    }

    /// Every ticket, a run that was never started, free to start or not, in the order of the queue, without the lock of
    /// the run, as `Apart` says.
    pub fn tickets(&self) -> Vec<Ticket> {
        let (apart, tickets) = (self.map_apart(), self.kept_tickets());
        let mut found: Vec<(SystemTime, Ticket)> = apart
            .values()
            .filter_map(|apart| {
                let view = lock(&apart.view);

                Some((view.queued, ticket_of(&view, &tickets)?))
            })
            .collect();

        found.sort_by_key(|(queued, ticket)| tickets.rank(&ticket.name, *queued));
        found.into_iter().map(|(_, ticket)| ticket).collect()
    }

    /// The user says that the work of the run `name` is merged: a run that is over, cleaned or not, by the name that the
    /// tickets have in `after`. Gives the names of the tickets that go in the queue by it, none when it was said before.
    /// `None` when there is no such run.
    ///
    /// # Errors
    ///
    /// When the run is not over, or it cannot be kept.
    pub async fn merged(&self, name: &str) -> Option<Result<Vec<String>, RunError>> {
        // First, as `restart` and `clean`, and until the merge is kept: the run does not go on meanwhile.
        let queuing = self.queuing.lock().await;

        match self.run(name).await {
            Some(run) if run.is_ticket() => {
                return Some(Err(RunError::NotNow(
                    "the run is not started: it has no work to merge".to_owned(),
                )));
            }
            Some(run) if !run.is_over() => {
                let why = "its work is merged once it ended or was stopped";

                return Some(Err(run.not_now(why)));
            }
            Some(_) => {}
            None => match self.is_known(name).await {
                Ok(true) => {}
                Ok(false) => return None,
                Err(error) => return Some(Err(error)),
            },
        }

        Some(self.mark_merged(&queuing, name).await)
    }

    /// Keeps that the work of the run `name` is merged, and wakes the queue for the tickets that waited for it alone,
    /// whose names it gives. The one place that says so, for the user alone, by [`Runs::merged`]: the merge that flow sees
    /// by itself ends the task of a run, and frees no ticket. Its caller has seen that the run is over since it holds
    /// `queuing`: one that went on meanwhile would count as merged.
    async fn mark_merged(
        &self,
        queuing: &Queuing<'_>,
        name: &str,
    ) -> Result<Vec<String>, RunError> {
        let merged = self.change_tickets(queuing, |tickets| Ok(tickets.merge(name)));
        let mut freed = merged.await?;

        {
            let apart = self.map_apart();

            let tickets = self.kept_tickets();

            freed.retain(|name| {
                let apart = apart.get(name);

                apart.is_some_and(|apart| is_in_queue(&lock(&apart.view), &tickets))
            });
        }

        self.changed(name);
        self.tell_after(name);
        self.moved.notify_one();
        Ok(freed)
    }

    /// Tells that each ticket that comes after the run `name` changed, as that run is merged, or is merged no more.
    fn tell_after(&self, name: &str) {
        for ticket in self.tickets() {
            if ticket.after.iter().any(|after| after == name) {
                self.changed(&ticket.name);
            }
        }
    }

    /// The run `name`, for the caller alone until it drops it. It waits for who has it.
    pub async fn run(&self, name: &str) -> Option<Held<H, S, F>> {
        let run = Arc::clone(self.map().get(name)?);

        Some(run.lock_owned().await)
    }

    /// The journal of the run `name`: one of the list, else one cleaned, in `cleaned/`, named as its folder there. `None`
    /// when there is no such run: a name that is not one plain part of a path is none, so no file out of `cleaned/` is
    /// read.
    ///
    /// # Errors
    ///
    /// When the journal of a cleaned run cannot be read, or is wrong.
    pub async fn journal(&self, name: &str) -> Option<Result<Vec<Entry>, RunError>> {
        match self.entries(name).await {
            Some(entries) => Some(Ok(entries)),
            None => self.cleaned_journal(name).await,
        }
    }

    /// What the branch of the run `name` changes against main, read from git in its worktree, `None` when the run is not
    /// in the list. It takes no lock of the run, as `Apart` says: a read never waits for an agent.
    ///
    /// # Errors
    ///
    /// When the run has no worktree, its worktree is gone, its repository has no main, or git fails.
    pub async fn changes_of(&self, name: &str) -> Option<Result<Changes, ChangesError>> {
        let Some(worktree) = self.detail(name)?.worktree else {
            return Some(Err(ChangesError::NoWorktree));
        };

        Some(self.source.changes(Path::new(&worktree)).await)
    }

    /// Every entry of the journal of the run `name`, in order, `None` when it is not in the list, without the lock of the
    /// run, as `Apart` says. The copy is made on a thread of its own, as a push holds the journal while it syncs its file.
    pub async fn entries(&self, name: &str) -> Option<Vec<Entry>> {
        let journal = Arc::clone(&self.map_apart().get(name)?.journal);

        Some(copy(journal).await)
    }

    /// Each conversation that the run `name` began, in order, `None` when it is not in the list, without the lock of
    /// the run, as `Apart` says.
    pub fn conversations(&self, name: &str) -> Option<Vec<Conversation>> {
        let apart = self.map_apart();

        let talks = lock(&apart.get(name)?.talks);

        Some(
            talks
                .conversations
                .iter()
                .map(|(talk, _)| talk.clone())
                .collect(),
        )
    }

    /// The part of the conversation `id` of the run `name` that `reading` says. `None` when the run is not in the
    /// list.
    ///
    /// # Errors
    ///
    /// When the run began no conversation `id`, or the runner cannot read it.
    pub async fn conversation(
        &self,
        name: &str,
        id: &str,
        reading: Reading,
    ) -> Option<Result<ConversationPart, RunError>> {
        let following = match self.follow(name, id, 0)? {
            Ok(following) => following,
            Err(error) => return Some(Err(error)),
        };

        Some(following.read(reading).await)
    }

    /// The conversation `id` of the run `name`, followed from `from`. `None` when the run is not in the list. The
    /// runner is never asked for a conversation that the run did not begin.
    ///
    /// # Errors
    ///
    /// When the run began no conversation `id`, or has no worktree.
    pub fn follow(
        &self,
        name: &str,
        id: &str,
        from: u64,
    ) -> Option<Result<Following<H>, RunError>> {
        let apart = self.map_apart();
        let apart = apart.get(name)?;
        let talks = lock(&apart.talks);
        let began = talks.conversations.iter().find(|(began, _)| began.id == id);
        let Some((id, worktree)) =
            began.and_then(|(began, worktree)| Some((began.id.parse::<Uuid>().ok()?, worktree)))
        else {
            return Some(Err(RunError::NoConversation(id.to_owned())));
        };

        let Some(worktree) = worktree.clone() else {
            return Some(Err(RunError::NotNow("the run has no worktree".to_owned())));
        };

        let voices = Voices {
            journal: Arc::clone(&apart.journal),
            saying: Arc::clone(&apart.saying),
        };

        Some(Ok(Following::new(
            self.runner.clone(),
            worktree,
            id,
            voices,
            Arc::downgrade(&apart.talks),
            from,
        )))
    }

    /// The journal of the cleaned run `name`, `None` when there is none.
    async fn cleaned_journal(&self, name: &str) -> Option<Result<Vec<Entry>, RunError>> {
        let file = self.cleaned_folder(name)?.join(JOURNAL);
        let path = file.clone();

        match blocking(move || journal::read(&path)).await {
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            read => Some(read.map_err(in_file(&file))),
        }
    }

    /// The folder of the cleaned run `name`, were there one. `None` when the name is not one plain part of a path: no
    /// folder out of `cleaned/` is given.
    fn cleaned_folder(&self, name: &str) -> Option<PathBuf> {
        let mut parts = Path::new(name).components();
        let is_plain = matches!(
            (parts.next(), parts.next()),
            (Some(Component::Normal(part)), None) if part == name
        );

        is_plain.then(|| self.folder.join(CLEANED).join(name))
    }

    /// Whether flow has a run `name`: in the list, left out of it at the start, or cleaned.
    async fn is_known(&self, name: &str) -> Result<bool, RunError> {
        if self.map().contains_key(name) || self.set_unread().contains(name) {
            return Ok(true);
        }

        let Some(folder) = self.cleaned_folder(name) else {
            return Ok(false);
        };

        tokio::fs::try_exists(&folder)
            .await
            .map_err(in_file(&folder))
    }

    /// The program of the agents, which reads what it told at the end of a turn, for [`Runs::turn_ended`], and writes the
    /// answer.
    pub fn harness(&self) -> &dyn Harness {
        &*self.runner.harness
    }

    /// Takes the end of a turn of `conversation` in the run `name`, and gives what to tell its agent, if anything. `None`
    /// when there is no such run.
    pub async fn turn_ended(
        &self,
        name: &str,
        conversation: &str,
        turn: Turn,
    ) -> Option<Result<Option<String>, RunError>> {
        let came = Instant::now();
        // Before the run, which may be waiting for it to write to the agent.
        let turns = self.map_apart().get(name).map(|apart| apart.turns.clone());

        if turns.is_some_and(|turns| turns.end(conversation)) {
            return Some(Ok(None));
        }

        let mut run = self.run(name).await?;

        // It waited for a look that saw the agent at rest, and asked it for its report. The maintainer must know of a turn
        // that was cut, all the same.
        if !matches!(turn, Turn::Cut { .. }) && run.has_asked_since(came) {
            return Some(Ok(None));
        }

        Some(run.turn_ended(conversation, turn).await)
    }

    /// The news of each run that waits for the maintainer: one that ended waits until they clean it.
    pub async fn waiting(&self) -> Vec<News> {
        let mut waiting = Vec::new();

        for (name, run) in self.all() {
            waiting.extend(run.lock().await.news(&name));
        }

        waiting
    }

    /// The end of the run `name`, once the maintainer is done with it: [`Run::clean`] removes the worktree that flow made,
    /// and its folder, with its journal, goes to `cleaned/` in the folder of the runs. It leaves every list. A run that was
    /// over and that flow could not read is cleaned as its file tells its worktree. A ticket is stopped, then cleaned: it
    /// is how it is taken away. What waits for the run still does, unless its work is merged. Gives where its folder
    /// went, or `None` when there is no such run.
    ///
    /// # Errors
    ///
    /// When the run is not over, and is no ticket, its worktree stays, or its folder cannot be put away: it stays a run
    /// of flow.
    pub async fn clean(&self, name: &str) -> Option<Result<PathBuf, RunError>> {
        // First, as `queue` and `restart`: no run takes its name, nor goes on in it, while it goes.
        let queuing = self.queuing.lock().await;
        let run = self.run(name).await;

        if run.is_none() && !self.set_unread().contains(name) {
            return None;
        }

        let cleaned = async {
            let folder = match run {
                Some(mut run) => {
                    // With its lock: a launch that had just picked it finds it stopped.
                    if run.is_ticket() {
                        run.stop().await?;
                    }

                    run.clean().await?;
                    run.folder().to_owned()
                }
                None => {
                    let folder = self.folder.join(name);

                    clean_unread(&self.source, &folder).await?;
                    folder
                }
            };
            // Its folder may have the name of a run cleaned before, and must not have the name of another run of the
            // list: `runs_journal` reads the list first, so the journal put away under that name could never be read.
            let cleaned = self.folder.join(CLEANED);
            let put_away = new_folder_but(&cleaned, name, Some(&self.folder), Some(name));
            let (_, put_away) = put_away.await?;

            tokio::fs::rename(&folder, &put_away)
                .await
                .map_err(in_file(&put_away))?;
            self.map().remove(name);
            self.map_apart().remove(name);
            self.set_unread().remove(name);
            self.forget_ticket(&queuing, name).await;
            self.changed(name);
            Ok(put_away)
        };

        Some(cleaned.await)
    }

    /// Has the run `name` go on alone, until it is dropped: it acts on a report that flow had no time to act on, asks an agent
    /// that stopped meanwhile for its report, sees each agent that ends, looks where its pull request is, and tells its
    /// news, after what the user knows from `told`.
    fn watch(
        &self,
        name: &str,
        run: &Shared<H, S, F>,
        mut at_work: watch::Receiver<Option<H::Session>>,
        mut told: Mark,
    ) {
        let (name, host) = (name.to_owned(), self.runner.host.clone());
        let run = Arc::downgrade(run);
        let (news, moved) = (self.news.clone(), Arc::clone(&self.moved));

        tokio::spawn(async move {
            let mut has_looked = act(&name, &run, true).await;
            let mut ready = None;

            loop {
                let session = at_work.borrow_and_update().clone();

                let next_look = tell(&name, &run, &mut told, &mut ready, &news).await;

                moved.notify_one();

                let ended = async {
                    let Some(session) = session else {
                        return std::future::pending().await;
                    };

                    if let Err(error) = host.ended(&session).await {
                        tracing::error!("{name}: {error}");
                        // Two looks in a row would see the same.
                        tokio::time::sleep(AGAIN).await;
                    }
                };

                tokio::select! {
                    changed = at_work.changed() => if changed.is_err() {
                        return;
                    },
                    () = ended => {
                        // Out of the race: the change that it makes must not drop it halfway.
                        has_looked = act(&name, &run, false).await;

                        // There is no change when the look failed, or the agent is still there.
                        let _ = tokio::time::timeout(AGAIN, at_work.changed()).await;
                    }
                    () = tokio::time::sleep(AGAIN), if !has_looked => {
                        has_looked = act(&name, &run, false).await;
                    }
                    () = until(next_look) => {
                        has_looked = act(&name, &run, false).await;
                    }
                }
            }
        });
    }

    /// Waits until no run is busy, and keeps each one from going on: flow can then stop.
    pub async fn close(&self) {
        self.closes.store(true, Ordering::Relaxed);

        // Never given back.
        std::mem::forget(self.queuing.lock().await);
        std::mem::forget(self.launching.lock().await);

        for (_, run) in self.all() {
            std::mem::forget(run.lock_owned().await);
        }
    }

    fn all(&self) -> Vec<(String, Shared<H, S, F>)> {
        let runs = self.map();

        runs.iter()
            .map(|(name, run)| (name.clone(), Arc::clone(run)))
            .collect()
    }

    fn set_unread(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.unread.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn kept_tickets(&self) -> MutexGuard<'_, Tickets> {
        // They are put there whole, whatever panicked.
        self.tickets.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn map_apart(&self) -> MutexGuard<'_, BTreeMap<String, Apart>> {
        self.apart.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn map(&self) -> MutexGuard<'_, BTreeMap<String, Shared<H, S, F>>> {
        // The map is whole at each step, whatever panicked.
        self.runs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The ticket of `view`, `None` when it is none.
fn ticket_of(view: &Shown, tickets: &Tickets) -> Option<Ticket> {
    let name = &view.detail.run.name;

    Some(Ticket {
        name: name.clone(),
        run: view.ticket.clone()?,
        to_sort: tickets.is_to_sort(name),
        after: tickets.after(name).to_vec(),
        waits_for: tickets.waits_for(name),
        problem: view.problem.clone(),
    })
}

/// Whether the run of `view` is a ticket in the queue: it is not to sort, waits for nothing, and its workflow was read.
/// The one place that says so.
fn is_in_queue(view: &Shown, tickets: &Tickets) -> bool {
    view.ticket.is_some() && view.problem.is_none() && tickets.is_free(&view.detail.run.name)
}

/// What `view` shows in the list of the runs, `None` for a ticket that is not in the queue yet.
fn listed<'a>(view: &'a Shown, tickets: &Tickets) -> Option<&'a RunDetail> {
    let is_listed = view.ticket.is_none() || is_in_queue(view, tickets);

    is_listed.then_some(&view.detail)
}

/// What the maintainer wanted before flow stopped, in `file`.
async fn wanted(file: &Path) -> Result<Option<u32>, RunError> {
    let text = match tokio::fs::read_to_string(file).await {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        text => text.map_err(in_file(file))?,
    };
    let wanted = text.trim().parse();

    wanted
        .map(Some)
        .map_err(|error| in_file(file)(io::Error::new(io::ErrorKind::InvalidData, error)))
}

/// Has the run `name` look at its agent, when it is still there, and act before on its last report when it `is_new` to flow.
/// What goes wrong is logged, as nobody asked for it. Says whether there is no need to look again.
async fn act<H: Host, S: SourceControl, F: Forge>(
    name: &str,
    run: &Weak<AsyncMutex<Run<H, S, F>>>,
    is_new: bool,
) -> bool {
    let Some(run) = run.upgrade() else {
        return true;
    };
    let mut run = run.lock().await;
    let advanced = match is_new {
        true => run.advance().await,
        false => Ok(()),
    };
    let done = match advanced {
        Ok(()) => run.look().await,
        error => error,
    };

    if let Err(error) = &done {
        tracing::error!("{name}: {error}");
    }

    done.is_ok() && !run.is_to_look_again()
}

/// Where a run is: its status, and the length of its journal, as it may ask twice.
type Mark = (Status, usize);

fn mark<H: Host, S: SourceControl, F: Forge>(run: &Run<H, S, F>) -> Mark {
    (run.status().clone(), run.entries().len())
}

/// Tells the news of the run `name` when it went on since `told`. That it is ready is told once in a stay at its state,
/// and again after a pause: `ready` is the length of its journal the last time, which grows only when the run leaves
/// the state. Gives when to look at its pull request, `None` when there is nothing to look at.
async fn tell<H: Host, S: SourceControl, F: Forge>(
    name: &str,
    run: &Weak<AsyncMutex<Run<H, S, F>>>,
    told: &mut Mark,
    ready: &mut Option<usize>,
    news: &UnboundedSender<News>,
) -> Option<tokio::time::Instant> {
    let run = run.upgrade()?;
    // Free only between two steps of the run: it is not seen halfway.
    let run = run.lock().await;
    let (now, next_look) = (mark(&run), run.next_look());

    if now == *told {
        return next_look;
    }

    // The last that they heard is then that it is paused.
    if matches!(now.0, Status::Paused { .. }) {
        *ready = None;
    }

    let is_ready = matches!(now.0, Status::Ready { .. });
    let is_again = is_ready && ready.replace(now.1) == Some(now.1);

    *told = now;

    if let Some(last) = run.news(name).filter(|_| !is_again) {
        // With nobody to read it, flow stops.
        let _ = news.send(last);
    }

    next_look
}

/// Waits until `at`, for ever when it is `None`.
async fn until(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// What [`Runs::earlier`] reads in the file of a run: serde skips the rest of it.
#[derive(Deserialize)]
struct Seen {
    opening: Opening,
    queued: SystemTime,
    #[serde(default)]
    started: Option<bool>,
}

/// The name of a run of `opening`, such as `flow-12` for the subject `#12`, of characters that a path and a header both
/// take.
fn name_of(opening: &Opening) -> String {
    let repo = opening.repo.rsplit('/').next().unwrap_or_default();
    let name = format!("{repo}-{}", opening.subject);
    let name: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();

    // `#12` gives `flow-12`, and not `flow--12`, as the subject `12` did before.
    name.split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// The folders of `folder` that hold a run, in order.
async fn names(folder: &Path) -> io::Result<Vec<String>> {
    tokio::fs::create_dir_all(folder).await?;

    let mut entries = tokio::fs::read_dir(folder).await?;
    let mut names = Vec::new();

    while let Some(entry) = entries.next_entry().await? {
        if let Ok(name) = entry.file_name().into_string()
            && entry.path().is_dir()
            && tokio::fs::try_exists(entry.path().join(crate::run::KEPT)).await?
        {
            names.push(name);
        }
    }

    names.sort();
    Ok(names)
}

/// Every entry of `journal`, copied on a thread of its own: a push holds it while it syncs its file, which would block
/// the runtime.
async fn copy(journal: Arc<Mutex<Journal>>) -> Vec<Entry> {
    blocking(move || Ok(lock(&journal).entries().to_vec()))
        .await
        .expect("a copy of the journal does not panic, and the runtime runs while it is awaited")
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread;
    use std::time::Duration;

    use flow_api::What;
    use tokio::sync::oneshot;

    use super::copy;
    use crate::journal::Journal;
    use crate::run::lock;

    /// A push holds the journal while it syncs its file. On a runtime of one thread, a read that waited for it there
    /// would keep the runtime from anything else until the push ends: here, from the task that lets it end.
    #[tokio::test]
    async fn a_read_of_the_journal_leaves_the_runtime_free_while_a_push_holds_it() {
        let folder = tempfile::tempdir().expect("a folder");
        let mut journal = Journal::open(&folder.path().join("journal.jsonl")).expect("it opens");
        let said = What::Message {
            to: "writer".to_owned(),
            words: "x".to_owned(),
        };

        journal.push("maintainer", said).expect("it is written");

        let whole = journal.entries().to_vec();
        let journal = Arc::new(Mutex::new(journal));
        let (held, is_held) = oneshot::channel();
        let (end, ends) = mpsc::channel::<()>();
        let (came, has_come) = oneshot::channel();
        let pushing = Arc::clone(&journal);

        thread::spawn(move || {
            let _push = lock(&pushing);

            held.send(()).expect("the test waits for it");
            // Only so that a read that blocks the runtime fails, rather than hangs.
            came.send(ends.recv_timeout(Duration::from_secs(5)).is_ok())
                .expect("the test waits for it");
        });
        is_held.await.expect("the journal is held");
        tokio::spawn(async move { end.send(()).expect("the push waits for it") });

        assert_eq!(copy(journal).await, whole);
        assert!(
            has_come.await.expect("the push ends"),
            "the read blocked the runtime"
        );
    }
}
