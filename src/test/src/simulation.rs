//! Random runs of a workflow, with made-up reports and no agent: each run must end, or come to the task that its
//! `cases.toml` names `stuck`, which tells the maintainer. Now and then, the maintainer sends a run to a state, even one
//! that has ended. Before its report, the agent of a task asks the tasks of its `asks`. Each prompt gives one report of
//! a task at most.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::{fmt, thread};

use flow_api::{Entry, Form, Outcome, Point, Report, Said, What};
use flow_core::journal::reports;
use flow_core::workflow::{Facts, Kind, Loaded, Memory, Points, QUESTION, Workflow};
use flow_core::{CheckError, check};

use crate::made_up::{MARKER, answer, push, question, report, run, step, words};
use crate::{Cases, Draw, Failure, Wrong};

/// The most cores that the runs take: the machine has other work, such as the agents of flow.
const CORES: usize = 8;

/// How many times a run comes to `stuck` before the maintainer stops it.
const PATIENCE: u32 = 5;

/// How many times a made-up agent mends a report that the workflow refuses, at most.
const MENDS: u32 = 100;

/// How many times the maintainer sends a run to a state, at most.
const RESTARTS: u32 = 6;

/// A made-up report that `workflow` takes, as flow keeps it, with the ids that it gives: as an agent mends the one that
/// its checks refuse, another one is drawn, up to `MENDS` times. `memory` follows `journal`.
fn mended(
    task: &str,
    head: u64,
    journal: &[Entry],
    memory: &mut Memory,
    is_hard: bool,
    draw: &mut Draw,
    workflow: &Workflow,
) -> Result<What, CheckError> {
    let mut tries = 0;

    if workflow.is_published(task) {
        // flow writes it itself, with no point: the work is merged, or it is red, and always red in a hard run.
        let outcome = match is_hard || draw.under(2) == 0 {
            true => Outcome::Failed,
            false => Outcome::Done,
        };

        return Ok(report(task, outcome, head, Vec::new()));
    }

    loop {
        let what = random_report(task, head, journal, is_hard, draw, &workflow.points);

        let What::Report { report, answers } = &what else {
            return Ok(what);
        };

        match check(report, task, &head.to_string(), journal, memory, workflow) {
            Ok(checked) => {
                return Ok(What::Report {
                    report: checked.report,
                    answers: answers.clone(),
                });
            }
            Err(CheckError::Refused(_)) if tries < MENDS => tries += 1,
            Err(error) => return Err(error),
        }
    }
}

/// The report of a made-up agent, which may give any point of the kinds of `points`, whatever its task. When
/// `is_hard`, it always finds something: a point of each kind at least.
fn random_report(
    task: &str,
    head: u64,
    journal: &[Entry],
    is_hard: bool,
    draw: &mut Draw,
    points: &Points,
) -> What {
    // An agent that had nothing to do finds nothing.
    let outcome = match !is_hard && draw.under(8) == 0 {
        true => Outcome::NothingToDo,
        false => Outcome::Done,
    };
    let earlier = named(journal, points);
    let existing = existing(journal, points);
    let mut made = Vec::new();

    // A guard may read any kind of point. There is no `question`: flow handles it before the guards.
    let kinds = points.kinds().iter().filter(|(name, _)| *name != QUESTION);

    for (name, kind) in kinds {
        let count = match (is_hard, outcome) {
            (true, _) => 1,
            (false, Outcome::NothingToDo) => 0,
            // Each kind now and then, as a real report has few points.
            (false, _) if draw.under(3) > 0 => 0,
            (false, _) => 1 + draw.under(2),
        };

        // The ids of the points of this kind that exist: each point that names one takes it, so none names it again.
        let mut ids = existing.get(name.as_str()).cloned().unwrap_or_default();

        for _ in 0..count {
            made.extend(random_point(
                name, kind, &mut ids, &existing, &earlier, draw,
            ));
        }
    }

    report(task, outcome, head, made)
}

/// A point of `kind`, with each of its keys that can be left out a third of the time, as a rule of the workflow may ask
/// for one: more often, the rules refuse most reports, and the runs are slow. A text names an earlier one, as `again` or
/// a `fixed` does. A key of the form `id` is left out 3 times out of 4, for flow to give it, and else takes one of
/// `ids`, those of the points of its kind that the report does not name yet, which it leaves. A `ref <kind>` names one
/// of the `existing` points of its kind, and a `refs <kind>` some of them, none maybe. With none to name, a `ref` that
/// can be left out is, and else the point is: there is nothing for it to name.
fn random_point(
    name: &str,
    kind: &Kind,
    ids: &mut Vec<&str>,
    existing: &BTreeMap<&str, Vec<&str>>,
    earlier: &[&str],
    draw: &mut Draw,
) -> Option<Point> {
    let mut point = Point::new(name, []);

    for (key, declared) in &kind.keys {
        if declared.form == Form::Id {
            if !ids.is_empty() && draw.under(4) == 0 {
                let id = ids.swap_remove(draw.under(ids.len() as u64) as usize);

                point.keys.insert(key.clone(), Said::from(id));
            }

            continue;
        }

        if !declared.is_required && draw.under(3) > 0 {
            continue;
        }

        if let Form::Ref(of) | Form::Refs(of) = &declared.form {
            let named = existing.get(of.as_str()).map_or(&[][..], Vec::as_slice);
            let said = match &declared.form {
                Form::Refs(_) => {
                    let some = named.iter().filter(|_| draw.under(2) == 0);

                    Said::Texts(some.map(|id| (*id).to_owned()).collect())
                }
                _ if named.is_empty() && declared.is_required => return None,
                _ if named.is_empty() => continue,
                _ => Said::from(named[draw.under(named.len() as u64) as usize]),
            };

            point.keys.insert(key.clone(), said);
            continue;
        }

        // Another text always names an earlier one, as `again` does: `text` or `where` are read by no guard.
        let named = match earlier.is_empty() {
            true => None,
            false => Some(earlier[draw.under(earlier.len() as u64) as usize]),
        };
        let said = match &declared.form {
            Form::OneOf(values) => {
                Said::Text(values[draw.under(values.len() as u64) as usize].clone())
            }
            Form::Texts => Said::Texts(vec!["x".to_owned()]),
            Form::Text | Form::Id => Said::from(named.unwrap_or("x")),
            Form::Ref(_) | Form::Refs(_) => unreachable!("a key that names a point is drawn above"),
        };

        point.keys.insert(key.clone(), said);
    }

    Some(point)
}

/// The ids of the points of each kind with a key of the form `id`, in the reports of `journal` that a guard reads,
/// each once: those that a point may name.
fn existing<'a>(journal: &'a [Entry], kinds: &Points) -> BTreeMap<&'a str, Vec<&'a str>> {
    let mut existing: BTreeMap<&str, Vec<&str>> = BTreeMap::new();

    for point in reports(journal).flat_map(|(_, report)| &report.points) {
        let Some(key) = kinds.kinds().get(&point.kind).and_then(Kind::id_key) else {
            continue;
        };
        let Some(id) = point.text(key) else {
            continue;
        };
        let ids = existing.entry(point.kind.as_str()).or_default();

        if !ids.contains(&id) {
            ids.push(id);
        }
    }

    existing
}

/// The last texts that the points of `journal` named, such as their `id` and their `again`, which a made-up agent may
/// name again. Its other texts are `x`.
fn named<'a>(journal: &'a [Entry], kinds: &Points) -> Vec<&'a str> {
    let points = reports(journal).flat_map(|(_, report)| &report.points);
    let mut named: Vec<&str> = Vec::new();

    for point in points {
        let kind = &kinds.kinds()[&point.kind];
        let texts =
            point
                .keys
                .iter()
                .filter_map(|(key, said)| match (said, &kind.keys[key].form) {
                    (Said::Text(text), Form::Text | Form::Id) if text != "x" => Some(text.as_str()),
                    _ => None,
                });

        for text in texts {
            named.retain(|known| *known != text);
            named.push(text);
        }
    }

    named[named.len().saturating_sub(6)..].to_vec()
}

/// The state where the maintainer sends the run, now and then: any one, as a restart can lead to each. A run that
/// ended, with the states it went through as `ended`, is always sent on, and to a task it has not been to when there is
/// one, as to a merge that only the maintainer starts: else its lines would be seldom tried.
fn random_restart(
    workflow: &Workflow,
    journal: &mut Vec<Entry>,
    restarts: &mut u32,
    ended: Option<&BTreeSet<String>>,
    draw: &mut Draw,
) -> Option<String> {
    if *restarts >= RESTARTS || (ended.is_none() && draw.under(16) != 0) {
        return None;
    }

    let all: Vec<&String> = workflow.states.keys().collect();
    let new: Vec<&String> = all
        .iter()
        .copied()
        .filter(|state| workflow.states[*state].task.is_some())
        .filter(|state| ended.is_some_and(|been| !been.contains(*state)))
        .collect();
    let states = if new.is_empty() { all } else { new };
    let state = states[draw.under(states.len() as u64) as usize].clone();
    let sent = What::Restart {
        state: state.clone(),
        words: "x".to_owned(),
    };

    *restarts += 1;
    push(journal, sent);
    Some(state)
}

/// Fills the prompt of `task` on `journal`, which `memory` follows, as its agent may have its conversation or a new one.
fn fill(
    loaded: &Loaded,
    task: &str,
    journal: &[Entry],
    memory: &mut Memory,
) -> Result<Vec<String>, Wrong> {
    let mut filled = Vec::new();

    for stateless in [true, false] {
        let facts = Facts { stateless, ..run() };
        let prompt = &loaded.prompts[task];
        let text = prompt
            .fill(&loaded.workflow, journal, memory, &facts)
            .map_err(|source| Wrong::Prompt {
                task: task.to_owned(),
                source,
            })?;

        once_each(task, &text, journal)?;
        filled.push(text);
    }

    Ok(filled)
}

/// Fails when `text`, the prompt of `task`, gives two reports of the same task: the journal grows with the run, and a
/// prompt has 120 KiB at most, so a prompt gives the last report of a task, and its agent reads the rest with
/// `task_journal`. Each made-up summary names its entry, so the reports that a prompt gives are found by their marker:
/// the same report given twice, such as `previous` and `last.x`, is one entry.
fn once_each(task: &str, text: &str, journal: &[Entry]) -> Result<(), Wrong> {
    let mut given: BTreeMap<&str, BTreeSet<i64>> = BTreeMap::new();

    for (at, _) in text.match_indices(MARKER) {
        let rest = &text[at + MARKER.len()..];
        let Some((number, _)) = rest.split_once('.') else {
            continue;
        };
        let Ok(n) = number.parse::<i64>() else {
            continue;
        };
        let Some(entry) = journal.iter().find(|entry| entry.n == n) else {
            continue;
        };
        let What::Report { report, .. } = &entry.what else {
            continue;
        };

        given.entry(report.task.as_str()).or_default().insert(n);
    }

    let Some((twice, entries)) = given.into_iter().find(|(_, entries)| entries.len() > 1) else {
        return Ok(());
    };

    Err(Wrong::Twice {
        task: task.to_owned(),
        twice: twice.to_owned(),
        entries: entries.into_iter().collect(),
    })
}

/// The question of the agent of `task` to the task `to`, with a text of its own, as the prompt of `to` must give it.
fn asking(task: &str, to: &str, head: u64, text: &str) -> (What, Report) {
    let mut asks = question(task, to, head);
    let What::Report { report, .. } = &mut asks else {
        unreachable!("a question is a report");
    };

    for point in &mut report.points {
        point.keys.insert("text".to_owned(), Said::from(text));
    }

    let report = report.clone();

    (asks, report)
}

/// A random run of one workflow, as it goes.
struct Walker<'a> {
    loaded: &'a Loaded,
    cases: &'a Cases,
    is_hard: bool,
    draw: Draw,
    journal: Vec<Entry>,
    /// The memory of the run, which follows `journal`.
    memory: Memory,
    head: u64,
    /// The tasks done since the maintainer was last told.
    quiet: u32,
    walk: Walk,
}

impl Walker<'_> {
    /// One more task with the maintainer told nothing: a step of the run, or an answer to an agent.
    fn count(&mut self) -> Result<(), Wrong> {
        self.quiet += 1;
        self.walk.quiet = self.walk.quiet.max(self.quiet);

        match self.quiet <= self.cases.most.max(100) {
            true => Ok(()),
            false => Err(Wrong::GoesRound),
        }
    }

    /// The agent of `task` asks the tasks of its `asks`, each as many times as it may when the run is hard, and else
    /// now and then: each question is checked as a real one, the prompt of the task asked is filled and gives it, and
    /// the answer is checked too. In a hard run, one question more is refused.
    fn ask(&mut self, task: &str) -> Result<(), Wrong> {
        let workflow = &self.loaded.workflow;
        // A task with no agent asks nobody.
        let Some(agent) = &workflow.tasks[task].agent else {
            return Ok(());
        };

        for (to, &most) in &workflow.tasks[task].asks {
            for _ in 0..most {
                if !self.is_hard && self.draw.under(3) > 0 {
                    break;
                }

                let text = format!("Question {} of {task} to {to}", self.journal.len());
                let (asks, report) = asking(task, to, self.head, &text);

                check(
                    &report,
                    task,
                    &self.head.to_string(),
                    &self.journal,
                    &mut self.memory,
                    workflow,
                )
                .map_err(|source| Wrong::Asks {
                    task: task.to_owned(),
                    to: to.clone(),
                    source,
                })?;
                push(&mut self.journal, asks);

                let filled = fill(self.loaded, to, &self.journal, &mut self.memory)?;

                if !filled.iter().all(|filled| filled.contains(&text)) {
                    return Err(Wrong::NoQuestion {
                        task: task.to_owned(),
                        to: to.clone(),
                    });
                }

                // The one that answers may do a part of the work.
                self.head += self.draw.under(2);

                let what = mended(
                    to,
                    self.head,
                    &self.journal,
                    &mut self.memory,
                    self.is_hard,
                    &mut self.draw,
                    workflow,
                )
                .map_err(Wrong::Report)?;

                push(&mut self.journal, answer(what, agent));
                self.count()?;
            }

            if !self.is_hard {
                continue;
            }

            let (_, report) = asking(task, to, self.head, "One more");
            let once_more = check(
                &report,
                task,
                &self.head.to_string(),
                &self.journal,
                &mut self.memory,
                workflow,
            );

            if !matches!(once_more, Err(CheckError::Refused(_))) {
                return Err(Wrong::AsksMore {
                    task: task.to_owned(),
                    to: to.clone(),
                    most,
                });
            }
        }

        Ok(())
    }
}

/// What a random run went through.
#[derive(Debug, Default)]
struct Walk {
    taken: BTreeSet<String>,
    /// The most tasks with the maintainer told nothing.
    quiet: u32,
}

/// Goes through a run, each report checked as a real one is. Only a run that `is_hard` is never restarted: it gives the
/// longest way of the workflow.
fn walk(loaded: &Loaded, cases: &Cases, seed: u64, is_hard: bool) -> Result<Walk, Wrong> {
    let workflow = &loaded.workflow;
    let mut walker = Walker {
        loaded,
        cases,
        is_hard,
        draw: Draw::new(seed),
        journal: Vec::new(),
        memory: workflow.memory(),
        head: 0,
        quiet: 0,
        walk: Walk::default(),
    };
    let mut state = workflow.first.clone();
    let (mut stuck, mut restarts) = (0, 0);
    // Draws of their own: the reports of a run are the same until the maintainer sends it somewhere.
    let mut sends = Draw::new(!seed);
    let mut been = BTreeSet::new();
    let mut restart = |journal: &mut Vec<Entry>, ended: Option<&BTreeSet<String>>| {
        if is_hard {
            return None;
        }

        random_restart(workflow, journal, &mut restarts, ended, &mut sends)
    };

    'run: loop {
        while let Some(task) = &workflow.states[&state].task {
            been.insert(state.clone());
            fill(loaded, task, &walker.journal, &mut walker.memory)?;
            walker.ask(task)?;

            // While its agent works, even before the first report.
            if let Some(to) = restart(&mut walker.journal, None) {
                (state, walker.quiet) = (to, 0);
                continue;
            }

            if cases.stuck.as_ref() == Some(task) {
                (stuck, walker.quiet) = (stuck + 1, 0);

                if stuck > PATIENCE {
                    break 'run;
                }

                let answer = What::Answer {
                    answers: "general".to_owned(),
                    words: "x".to_owned(),
                };

                push(&mut walker.journal, answer);
            } else {
                walker.count()?;
            }

            if walker.draw.under(12) == 0 {
                push(&mut walker.journal, words());
            }

            walker.head += u64::from(walker.draw.under(10) < 8);

            let Walker {
                journal,
                memory,
                draw,
                head,
                ..
            } = &mut walker;
            let what = mended(task, *head, journal, memory, is_hard, draw, workflow)
                .map_err(Wrong::Report)?;

            push(journal, what);

            // The run leaves its task, and the report of it is not acted on.
            if let Some(to) = restart(journal, None) {
                (state, walker.quiet) = (to, 0);
                continue;
            }

            let (id, to) = step(workflow, &state, journal, memory)?;

            walker.walk.taken.insert(id);
            state = to;
        }

        match restart(&mut walker.journal, Some(&been)) {
            Some(to) => state = to,
            None => break,
        }
    }

    Ok(walker.walk)
}

/// The seeds of the runs: each gives a usual run and a hard one, where each task finds something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Seeds {
    /// The runs of one seed, such as the one of a failure.
    One(u64),
    /// The seeds 1 to 40.
    #[default]
    Default,
    /// The seeds 1 to the number: each line of `next` must then be taken, as the 40 runs of the default may not try a
    /// line that only a long way takes.
    Runs(u64),
}

impl Seeds {
    /// The seeds, in their order.
    fn range(self) -> RangeInclusive<u64> {
        match self {
            Self::One(seed) => seed..=seed,
            Self::Default => 1..=40,
            Self::Runs(runs) => 1..=runs,
        }
    }
}

/// What the runs of a workflow went through.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Summary {
    /// The name of the workflow.
    pub workflow: String,
    /// The most tasks with the maintainer told nothing, in the usual runs.
    pub quiet: u32,
    /// The most tasks with the maintainer told nothing, in the hard runs, where each task finds something.
    pub hard_quiet: u32,
    /// The lines of `next` that no run took, by their `id`, in the order of the states.
    pub never: Vec<String>,
    /// The seeds of the runs.
    pub seeds: Seeds,
}

impl Summary {
    /// The lines of `next` that no run took, as a failure, when many runs were asked: with [`Seeds::Runs`] only, each
    /// line must be taken.
    pub fn never_taken(&self) -> Option<Failure> {
        if !matches!(self.seeds, Seeds::Runs(_)) || self.never.is_empty() {
            return None;
        }

        Some(Failure::NeverTaken {
            workflow: self.workflow.clone(),
            lines: self.never.clone(),
        })
    }
}

/// The line of the most tasks with the maintainer told nothing, then the one of the lines never taken, when there are
/// and they are no failure: else [`Summary::never_taken`] gives them.
impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            workflow,
            quiet,
            hard_quiet,
            never,
            ..
        } = self;

        write!(
            f,
            "{workflow}: at most {quiet} tasks with the maintainer told nothing, {hard_quiet} when each finds something"
        )?;

        if !never.is_empty() && self.never_taken().is_none() {
            write!(f, "\n{workflow}: never taken: {never:?}")?;
        }

        Ok(())
    }
}

/// The usual run and the hard one of `seed`.
fn runs_of(loaded: &Loaded, cases: &Cases, seed: u64) -> Result<(Walk, Walk), Wrong> {
    let usual = walk(loaded, cases, seed, false)?;
    let hard = walk(loaded, cases, seed, true)?;

    match hard.quiet <= cases.most {
        true => Ok((usual, hard)),
        false => Err(Wrong::Quiet(hard.quiet)),
    }
}

/// The usual run and the hard one of each seed, shared between the cores, of the workflow `name`.
///
/// # Errors
///
/// The first seed of each core that goes wrong, with what goes wrong, in the order of the seeds: a core stops there.
fn walks(
    name: &str,
    loaded: &Loaded,
    cases: &Cases,
    seeds: &RangeInclusive<u64>,
) -> Result<Vec<(Walk, Walk)>, Vec<Failure>> {
    let cores = thread::available_parallelism().map_or(1, |cores| cores.get().min(CORES));
    let of_core = |core| {
        let mut walks = Vec::new();

        for seed in seeds.clone().skip(core).step_by(cores) {
            match runs_of(loaded, cases, seed) {
                Ok(both) => walks.push(both),
                Err(wrong) => return Err((seed, wrong)),
            }
        }

        Ok(walks)
    };

    let mut all = Vec::new();
    let mut wrong = Vec::new();

    thread::scope(|scope| {
        let threads: Vec<_> = (0..cores)
            .map(|core| scope.spawn(move || of_core(core)))
            .collect();

        for thread in threads {
            match thread
                .join()
                .expect("a run gives what goes wrong, and never panics")
            {
                Ok(walks) => all.extend(walks),
                Err(failed) => wrong.push(failed),
            }
        }
    });

    if wrong.is_empty() {
        return Ok(all);
    }

    wrong.sort_by_key(|(seed, _)| *seed);

    let failures = wrong.into_iter().map(|(seed, wrong)| Failure::Run {
        workflow: name.to_owned(),
        seed,
        wrong: Box::new(wrong),
    });

    Err(failures.collect())
}

/// Goes through the usual run and the hard one of each of `seeds`, of the workflow `loaded`, named `name`, with its
/// `cases`. Each run must end, or come to the task of `stuck` more than 5 times, within `most` tasks with the
/// maintainer told nothing when each task finds something. It blocks, on several cores. When every run ends, it gives
/// what they went through, and [`Summary::never_taken`] the lines that no run took, with [`Seeds::Runs`].
///
/// # Errors
///
/// The runs that go wrong, each with its seed and in the order of the seeds, the first of each core at most: a core
/// stops at it.
pub fn simulate(
    name: &str,
    loaded: &Loaded,
    cases: &Cases,
    seeds: Seeds,
) -> Result<Summary, Vec<Failure>> {
    let walks = walks(name, loaded, cases, &seeds.range())?;

    let mut taken = BTreeSet::new();
    let (mut quiet, mut hard_quiet) = (0, 0);

    for (usual, hard) in walks {
        quiet = quiet.max(usual.quiet);
        hard_quiet = hard_quiet.max(hard.quiet);
        taken.extend(usual.taken);
        taken.extend(hard.taken);
    }

    let all = loaded
        .workflow
        .states
        .values()
        .flat_map(|state| &state.next);
    let never: Vec<String> = all
        .map(|transition| transition.id.clone())
        .filter(|id| !taken.contains(id))
        .collect();

    Ok(Summary {
        workflow: name.to_owned(),
        quiet,
        hard_quiet,
        never,
        seeds,
    })
}
