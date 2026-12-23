//! Goes through random runs of each workflow of `workflows/`, with made-up reports and no agent: each run must end, or
//! come to the task that its `cases.toml` names `stuck`, which tells the maintainer. Now and then, the maintainer sends a run to a state, even one
//! that has ended. Before its report, the agent of a task asks the tasks of its `asks`.
//!
//! It goes through them only when one of the variables below is given, as their runs take minutes: else it prints that
//! it took none. `cargo test --workspace` leaves them to a job of the CI of their own, which runs when `workflows/`,
//! `src/core/`, `src/api/`, the root `Cargo.toml`, `Cargo.lock` or the file of the CI change. The tests of the simulation on their own workflows, written here, always run.
//!
//! ```bash
//! FLOW_RUNS=300 cargo test --release -p flow-core --test simulation
//! ```
//!
//! - `FLOW_WORKFLOWS=<folder>` reads the workflows of another folder than `workflows/`;
//! - `FLOW_WORKFLOW=ultra` takes one workflow only;
//! - `FLOW_RUNS=8000` goes through more runs, best with `--release`, and each line of `next` must then be taken: the
//!   40 runs of the default may not try a line that only a long way takes;
//! - `FLOW_SEED=12` goes only through the runs of one seed, such as the one of a failure.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::{env, thread};

use cases::{Cases, folders};
use flow_api::{Outcome, Point, Report, Said};
use flow_core::journal::{Entry, What, reports};
use flow_core::workflow::{Facts, Form, Kind, Loaded, Memory, Points, QUESTION, Workflow};
use flow_core::{CheckError, check};
use made_up::{answer, push, question, report, run, step, words};

#[path = "fixtures/cases.rs"]
#[expect(
    dead_code,
    reason = "the simulation reads no case, only what the workflow needs"
)]
mod cases;
#[path = "fixtures/reports.rs"]
#[expect(dead_code, reason = "the simulation draws each key of its findings")]
mod made_up;

/// The most cores that the runs take: the machine has other work, such as the agents of flow.
const CORES: usize = 8;

/// How many times a run comes to `stuck` before the maintainer stops it.
const PATIENCE: u32 = 5;

/// How many times a made-up agent mends a report that the workflow refuses, at most.
const MENDS: u32 = 100;

/// How many times the maintainer sends a run to a state, at most.
const RESTARTS: u32 = 6;

/// Numbers drawn from a seed, always the same for one seed.
struct Draw(u64);

impl Draw {
    /// A number under `limit`.
    fn under(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}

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

/// Fills the prompt of `task` on `journal`, which `memory` follows, as its agent may have its conversation or a new one:
/// one that cannot be filled panics, with the seed of the run.
fn fill(
    name: &str,
    seed: u64,
    loaded: &Loaded,
    task: &str,
    journal: &[Entry],
    memory: &mut Memory,
) -> Vec<String> {
    let filled = [true, false].map(|stateless| {
        let facts = Facts { stateless, ..run() };

        loaded.prompts[task]
            .fill(&loaded.workflow, journal, memory, &facts)
            .unwrap_or_else(|error| panic!("{name}, seed {seed}: the prompt of {task}: {error}"))
    });

    filled.into()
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
    name: &'a str,
    seed: u64,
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
    fn count(&mut self) {
        self.quiet += 1;
        self.walk.quiet = self.walk.quiet.max(self.quiet);
        assert!(
            self.quiet <= self.cases.most.max(100),
            "{}, seed {}: the run goes round, with nobody told",
            self.name,
            self.seed
        );
    }

    /// The agent of `task` asks the tasks of its `asks`, each as many times as it may when the run is hard, and else
    /// now and then: each question is checked as a real one, the prompt of the task asked is filled and gives it, and
    /// the answer is checked too. In a hard run, one question more is refused.
    fn ask(&mut self, task: &str) {
        let (name, seed, workflow) = (self.name, self.seed, &self.loaded.workflow);
        let agent = &workflow.tasks[task].agent;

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
                .unwrap_or_else(|refused| {
                    panic!("{name}, seed {seed}: {task} asks {to}: {refused}")
                });
                push(&mut self.journal, asks);

                let filled = fill(name, seed, self.loaded, to, &self.journal, &mut self.memory);

                assert!(
                    filled.iter().all(|filled| filled.contains(&text)),
                    "{name}, seed {seed}: the prompt of {to} does not give the question of {task}"
                );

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
                .unwrap_or_else(|refused| panic!("{name}, seed {seed}: {refused}"));

                push(&mut self.journal, answer(what, agent));
                self.count();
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

            assert!(
                matches!(once_more, Err(CheckError::Refused(_))),
                "{name}, seed {seed}: {task} asks {to} more than {most} times"
            );
        }
    }
}

/// What a random run went through.
#[derive(Default)]
struct Walk {
    taken: BTreeSet<String>,
    /// The most tasks with the maintainer told nothing.
    quiet: u32,
}

/// Goes through a run, each report checked as a real one is. Only a run that `is_hard` is never restarted: it gives the
/// longest way of the workflow.
fn walk(name: &str, loaded: &Loaded, cases: &Cases, seed: u64, is_hard: bool) -> Walk {
    let workflow = &loaded.workflow;
    let mut walker = Walker {
        name,
        seed,
        loaded,
        cases,
        is_hard,
        draw: Draw(seed),
        journal: Vec::new(),
        memory: workflow.memory(),
        head: 0,
        quiet: 0,
        walk: Walk::default(),
    };
    let mut state = workflow.first.clone();
    let (mut stuck, mut restarts) = (0, 0);
    // Draws of their own: the reports of a run are the same until the maintainer sends it somewhere.
    let mut sends = Draw(!seed);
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
            fill(
                name,
                seed,
                loaded,
                task,
                &walker.journal,
                &mut walker.memory,
            );
            walker.ask(task);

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
                walker.count();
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
                .unwrap_or_else(|refused| panic!("{name}, seed {seed}: {refused}"));

            push(journal, what);

            // The run leaves its task, and the report of it is not acted on.
            if let Some(to) = restart(journal, None) {
                (state, walker.quiet) = (to, 0);
                continue;
            }

            let (id, to) = step(workflow, &state, journal, memory);

            walker.walk.taken.insert(id);
            state = to;
        }

        match restart(&mut walker.journal, Some(&been)) {
            Some(to) => state = to,
            None => break,
        }
    }

    walker.walk
}

/// The number in the variable `name` of the environment.
fn number(name: &str) -> Option<u64> {
    let text = env::var(name).ok()?;

    Some(text.parse().expect("a number"))
}

/// The usual run and the hard one of each seed, shared between the cores.
fn walks(
    name: &str,
    loaded: &Loaded,
    cases: &Cases,
    seeds: &RangeInclusive<u64>,
) -> Vec<(Walk, Walk)> {
    let cores = thread::available_parallelism().map_or(1, |cores| cores.get().min(CORES));
    let of_core = |core| {
        let seeds = seeds.clone().skip(core).step_by(cores);

        seeds.map(|seed| {
            let usual = walk(name, loaded, cases, seed, false);
            let hard = walk(name, loaded, cases, seed, true);

            assert!(
                hard.quiet <= cases.most,
                "{name}, seed {seed}: {} tasks with the maintainer told nothing",
                hard.quiet
            );
            (usual, hard)
        })
    };

    thread::scope(|scope| {
        let threads: Vec<_> = (0..cores)
            .map(|core| scope.spawn(move || of_core(core).collect::<Vec<_>>()))
            .collect();

        // One that panics has told its seed.
        threads
            .into_iter()
            .flat_map(|thread| thread.join().expect("each of its runs ends"))
            .collect()
    })
}

/// The variables that ask for the simulation of a folder of workflows.
const ASKED_BY: [&str; 4] = ["FLOW_RUNS", "FLOW_SEED", "FLOW_WORKFLOW", "FLOW_WORKFLOWS"];

#[test]
fn every_run_ends_or_is_stuck() {
    // The workflows of `workflows/` are examples, not the engine: `cargo test --workspace` leaves them to a job of the
    // CI of their own, as their runs take minutes.
    if !ASKED_BY.iter().any(|name| env::var_os(name).is_some()) {
        println!(
            "no run of a workflow taken: give FLOW_RUNS, FLOW_SEED, FLOW_WORKFLOW or FLOW_WORKFLOWS, such as \
             `FLOW_RUNS=300 cargo test --release -p flow-core --test simulation`"
        );
        return;
    }

    let seed = number("FLOW_SEED");
    let runs = number("FLOW_RUNS");
    let seeds = match seed {
        Some(seed) => seed..=seed,
        None => 1..=runs.unwrap_or(40),
    };

    for (name, folder) in folders() {
        let loaded = Loaded::open(&folder).unwrap_or_else(|error| panic!("{error}"));
        let cases = Cases::open(&folder);
        let mut taken = BTreeSet::new();
        let (mut quiet, mut hard_quiet) = (0, 0);

        for (usual, hard) in walks(&name, &loaded, &cases, &seeds) {
            quiet = quiet.max(usual.quiet);
            hard_quiet = hard_quiet.max(hard.quiet);
            taken.extend(usual.taken);
            taken.extend(hard.taken);
        }

        println!(
            "{name}: at most {quiet} tasks with the maintainer told nothing, {hard_quiet} when each finds something"
        );

        let all = loaded
            .workflow
            .states
            .values()
            .flat_map(|state| &state.next);
        let never: Vec<&str> = all
            .map(|transition| transition.id.as_str())
            .filter(|id| !taken.contains(*id))
            .collect();

        if !never.is_empty() {
            println!("{name}: never taken: {never:?}");
        }

        assert!(
            seed.is_some() || runs.is_none() || never.is_empty(),
            "{name}: never taken: {never:?}"
        );
    }
}

/// A workflow whose writer may ask the check twice in each of its turns, and writes 3 times when each check finds
/// something.
const ASKS: &str = r#"description = "Writes, with checks."
first = "Write"

[state.Write]
do = "write"
next = [
  { id = "W1", if = "size(report.points('finding')) > 0 && size(all.write) < 3", to = "Write" },
  { id = "W2", to = "End" },
]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high", stateless = false }
reader = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer", asks = { check = 2 } }
check = { prompt = "check.md", agent = "reader" }

[points.finding]
about = "Something to fix."
keys = { id = "text: Its name." }
"#;

#[test]
fn an_agent_asks_and_each_answer_counts() {
    let folder = tempfile::tempdir().expect("a folder");

    for (file, text) in [
        ("workflow.toml", ASKS),
        (
            "write.md",
            "Write. The check said {{ last.check.summary }}.",
        ),
        ("check.md", "Check."),
    ] {
        std::fs::write(folder.path().join(file), text).expect("it writes");
    }

    let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
    let cases = Cases::parse("most = 9").expect("cases");

    // The usual runs check each question and each answer, and the hard ones refuse a third question too.
    for (usual, hard) in walks("asks", &loaded, &cases, &(1..=40)) {
        // 3 writes, and 2 answers before each.
        assert_eq!(hard.quiet, 9);
        assert!(usual.taken.contains("W2"));
    }
}

/// A workflow whose findings are fixed by replies that name them, and fixed again until none is open.
const REPLIES: &str = r#"description = "Writes, then fixes what the check finds."
first = "Check"

[let]
open = "all.check.points('finding').filter(f, !all.fix.points('reply').exists(r, r.fixes == f.id || f.id in r.also))"

[state.Check]
do = "check"
next = [
  { id = "C1", if = "size(open) > 0 && size(all.check) < 4", to = "Fix" },
  { id = "C2", to = "End" },
]

[state.Fix]
do = "fix"
next = [{ id = "X1", to = "Check" }]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }

[tasks]
check = { prompt = "check.md", agent = "writer" }
fix = { prompt = "fix.md", agent = "writer" }

[points.finding]
about = "Something to fix."
keys = { id = "id: Its name.", again = "ref finding?: The same one, found before." }

[points.reply]
about = "A fix."
keys = { fixes = "ref finding: The finding fixed.", also = "refs finding: Others fixed with it." }
"#;

#[test]
fn a_made_up_point_names_points_that_exist() {
    let folder = tempfile::tempdir().expect("a folder");

    for (file, text) in [
        ("workflow.toml", REPLIES),
        ("check.md", "Check."),
        ("fix.md", "Fix {{ open.map(f, f.id) }}."),
    ] {
        std::fs::write(folder.path().join(file), text).expect("it writes");
    }

    let loaded = Loaded::open(folder.path()).unwrap_or_else(|error| panic!("{error}"));
    let cases = Cases::parse("most = 9").expect("cases");

    // Each made-up report is checked as a real one: a name that does not exist would be refused each time.
    for (usual, hard) in walks("replies", &loaded, &cases, &(1..=40)) {
        assert!(usual.taken.contains("C2") && hard.taken.contains("C2"));
    }
}
