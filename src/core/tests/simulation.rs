//! Goes through random runs of each workflow of `workflows/`, with made-up reports and no agent: each run must end, or
//! come to the task `stuck`, which tells the maintainer. Now and then, the maintainer sends a run to a state, even one
//! that has ended.
//!
//! ```bash
//! cargo test -p flow-core --test simulation
//! ```
//!
//! - `FLOW_WORKFLOW=ultra` takes one workflow only;
//! - `FLOW_RUNS=8000` goes through more runs, best with `--release`;
//! - `FLOW_SEED=12` goes only through the runs of one seed, such as the one of a failure.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::{env, fs, thread};

use flow_api::{Outcome, Point, Severity};
use flow_core::check;
use flow_core::journal::{Entry, What, reports};
use flow_core::workflow::{Loaded, Workflow};
use made_up::{finding, push, report, run, step, words};

#[path = "fixtures/reports.rs"]
mod made_up;

/// The task that tells the maintainer that the run goes round. By its name, for the tests only: flow knows no task.
const STUCK: &str = "stuck";

/// The most cores that the runs take: the machine has other work, such as the agents of flow.
const CORES: usize = 8;

/// How many times a run comes to `stuck` before the maintainer stops it.
const PATIENCE: u32 = 5;

/// How many times the maintainer sends a run to a state, at most.
const RESTARTS: u32 = 3;
/// How seldom the maintainer sends a run to a state: one in so many, while it works, and once it ended.
const WHILE_AT_WORK: u64 = 16;
const ONCE_ENDED: u64 = 2;

/// The folder of each workflow, or of the one in `FLOW_WORKFLOW`, by name.
fn folders() -> BTreeMap<String, PathBuf> {
    let all = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../workflows");
    let only = env::var("FLOW_WORKFLOW").ok();
    let folders: BTreeMap<_, _> = fs::read_dir(all)
        .expect("the folder of the workflows")
        .map(|entry| entry.expect("an entry"))
        .map(|entry| {
            (
                entry.file_name().into_string().expect("UTF-8"),
                entry.path(),
            )
        })
        .filter(|(name, _)| name != "shared" && only.as_ref().is_none_or(|only| only == name))
        .collect();

    assert!(!folders.is_empty(), "no workflow {only:?}");
    folders
}

/// The most tasks that the workflow `name` does with the maintainer told nothing, when each finds something.
fn limit(name: &str) -> u32 {
    match name {
        // Its longest way: each of its 3 reviews, with the study of the first two, then 3 fixes of the pull request. It is
        // 27 with real agents, as `code` finds no bug for the first review to name again.
        "ultra" => 28,
        // `code`, `review` and its fix, then 4 looks at the pull request with 3 fixes between them.
        "fast" => 10,
        _ => 100,
    }
}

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

/// The report of a made-up agent, which may say anything, whatever its task. When `is_hard`, it always finds something.
fn random_report(task: &str, head: u64, journal: &[Entry], is_hard: bool, draw: &mut Draw) -> What {
    let count = if is_hard { 1 } else { draw.under(3) };
    let mut points: Vec<Point> = (0..count)
        .map(|i| random_finding(&format!("F{}-{i}", journal.len()), journal, draw))
        .collect();

    // Some of the last findings, as one that was fixed long ago is not fixed again.
    for id in findings(journal, None).into_iter().rev().take(3) {
        if draw.under(3) > 0 {
            points.push(fixed(id));
        }
    }

    // A guard may read any kind of point. There is no `question`: flow handles it before the guards.
    let declined = findings(journal, None).pop().filter(|_| draw.under(2) == 0);

    points.extend(others(declined).into_iter().filter(|_| draw.under(4) == 0));

    let outcome = match !is_hard && draw.under(8) == 0 {
        true => Outcome::NothingToDo,
        false => Outcome::Done,
    };

    report(task, outcome, head, points)
}

/// A finding called `id`, often of the type of an earlier one when it is high.
fn random_finding(id: &str, journal: &[Entry], draw: &mut Draw) -> Point {
    if draw.under(2) == 0 {
        return finding(id, Severity::Low, None);
    }

    let earlier = findings(journal, Some(Severity::High));

    if earlier.is_empty() || draw.under(10) >= 7 {
        return finding(id, Severity::High, None);
    }

    let again = earlier[draw.under(earlier.len() as u64) as usize];

    finding(id, Severity::High, Some(again))
}

/// The ids of the findings of `journal`, or of those of `severity`.
fn findings(journal: &[Entry], severity: Option<Severity>) -> Vec<&str> {
    let points = reports(journal).flat_map(|(_, report)| &report.points);

    points
        .filter_map(|point| match point {
            Point::Finding {
                id, severity: its, ..
            } if severity.is_none_or(|severity| severity == *its) => Some(id.as_str()),
            _ => None,
        })
        .collect()
}

/// One point of each other kind. The departure is about the finding `declined`, if any.
fn others(declined: Option<&str>) -> [Point; 3] {
    let text = || "x".to_owned();

    [
        Point::Departure {
            text: text(),
            id: declined.map(str::to_owned),
            detail: None,
        },
        Point::FollowUp {
            text: text(),
            r#where: text(),
            detail: None,
        },
        Point::Answer {
            text: text(),
            r#where: text(),
            detail: None,
        },
    ]
}

fn fixed(id: &str) -> Point {
    Point::Fixed {
        text: "x".to_owned(),
        id: id.to_owned(),
        detail: None,
    }
}

/// The state where the maintainer sends the run, once in `odds`: any one, as a restart can lead to each. A run that
/// ended goes to one that only a restart reaches, when the workflow has some, as to a merge that only the maintainer
/// starts: else they would be seldom tried.
fn random_restart(
    workflow: &Workflow,
    journal: &mut Vec<Entry>,
    restarts: &mut u32,
    is_over: bool,
    draw: &mut Draw,
) -> Option<String> {
    let odds = if is_over { ONCE_ENDED } else { WHILE_AT_WORK };

    if *restarts >= RESTARTS || draw.under(odds) != 0 {
        return None;
    }

    let reached: BTreeSet<&String> = workflow
        .states
        .values()
        .flat_map(|state| &state.next)
        .map(|transition| &transition.to)
        .chain([&workflow.first])
        .collect();
    let all: Vec<&String> = workflow.states.keys().collect();
    let only_sent: Vec<&String> = all
        .iter()
        .copied()
        .filter(|state| !reached.contains(state))
        .collect();
    let states = match only_sent.is_empty() || !is_over {
        true => all,
        false => only_sent,
    };
    let state = states[draw.under(states.len() as u64) as usize].clone();
    let sent = What::Restart {
        state: state.clone(),
        words: "x".to_owned(),
    };

    *restarts += 1;
    push(journal, sent);
    Some(state)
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
fn walk(name: &str, loaded: &Loaded, seed: u64, is_hard: bool) -> Walk {
    let Loaded {
        workflow, prompts, ..
    } = loaded;
    let mut draw = Draw(seed);
    let mut journal = Vec::new();
    let mut walk = Walk::default();
    let (mut state, mut head) = (workflow.first.clone(), 0);
    let (mut stuck, mut quiet, mut restarts) = (0, 0, 0);
    // Draws of their own: the reports of a run are the same until the maintainer sends it somewhere.
    let mut sends = Draw(!seed);
    let mut restart = |journal: &mut Vec<Entry>, is_over| {
        if is_hard {
            return None;
        }

        random_restart(workflow, journal, &mut restarts, is_over, &mut sends)
    };

    'run: loop {
        while let Some(task) = &workflow.states[&state].task {
            prompts[task]
                .fill(workflow, &journal, &run())
                .unwrap_or_else(|error| {
                    panic!("{name}, seed {seed}: the prompt of {task}: {error}")
                });

            // While its agent works, even before the first report.
            if let Some(to) = restart(&mut journal, false) {
                (state, quiet) = (to, 0);
                continue;
            }

            if task == STUCK {
                (stuck, quiet) = (stuck + 1, 0);

                if stuck > PATIENCE {
                    break 'run;
                }

                let answer = What::Answer {
                    answers: "general".to_owned(),
                    words: "x".to_owned(),
                };

                push(&mut journal, answer);
            } else {
                quiet += 1;
                walk.quiet = walk.quiet.max(quiet);
                assert!(
                    quiet <= 100,
                    "{name}, seed {seed}: the run goes round, with nobody told"
                );
            }

            if draw.under(12) == 0 {
                push(&mut journal, words());
            }

            head += u64::from(draw.under(10) < 8);

            let what = random_report(task, head, &journal, is_hard, &mut draw);

            if let What::Report { report } = &what {
                let checked = check(report, task, &head.to_string(), &journal);

                checked.unwrap_or_else(|refused| panic!("{name}, seed {seed}: {refused}"));
            }

            push(&mut journal, what);

            // The run leaves its task, and the report of it is not acted on.
            if let Some(to) = restart(&mut journal, false) {
                (state, quiet) = (to, 0);
                continue;
            }

            let (id, to) = step(workflow, &state, &journal);

            walk.taken.insert(id);
            state = to;
        }

        match restart(&mut journal, true) {
            Some(to) => state = to,
            None => break,
        }
    }

    walk
}

/// The number in the variable `name` of the environment.
fn number(name: &str) -> Option<u64> {
    let text = env::var(name).ok()?;

    Some(text.parse().expect("a number"))
}

/// The usual run and the hard one of each seed, shared between the cores.
fn walks(name: &str, loaded: &Loaded, seeds: &RangeInclusive<u64>) -> Vec<(Walk, Walk)> {
    let cores = thread::available_parallelism().map_or(1, |cores| cores.get().min(CORES));
    let of_core = |core| {
        let seeds = seeds.clone().skip(core).step_by(cores);

        seeds.map(|seed| {
            let usual = walk(name, loaded, seed, false);
            let hard = walk(name, loaded, seed, true);

            assert!(
                hard.quiet <= limit(name),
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

#[test]
fn every_run_ends_or_is_stuck() {
    let seed = number("FLOW_SEED");
    let seeds = match seed {
        Some(seed) => seed..=seed,
        None => 1..=number("FLOW_RUNS").unwrap_or(40),
    };

    for (name, folder) in folders() {
        let loaded = Loaded::open(&folder).unwrap_or_else(|error| panic!("{error}"));
        let mut taken = BTreeSet::new();
        let (mut quiet, mut hard_quiet) = (0, 0);

        for (usual, hard) in walks(&name, &loaded, &seeds) {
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

        assert!(
            seed.is_some() || never.is_empty(),
            "{name}: never taken: {never:?}"
        );
    }
}
