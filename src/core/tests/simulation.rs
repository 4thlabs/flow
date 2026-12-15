//! Goes through random runs of each workflow of `workflows/`, with made-up reports and no agent: each run must end, or
//! come to the task `stuck`, which tells the maintainer.
//!
//! ```bash
//! cargo test -p flow-core --test simulation
//! ```
//!
//! - `FLOW_WORKFLOW=ultra` takes one workflow only;
//! - `FLOW_RUNS=8000` goes through more runs, best with `--release`;
//! - `FLOW_SEED=12` goes only through the runs of one seed, such as the one of a failure.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{env, fs};

use flow_api::{Outcome, Point, Severity};
use flow_core::journal::{Entry, What, reports};
use flow_core::{Prompt, Workflow, check};
use made_up::{finding, push, report, run, step, words};

#[path = "fixtures/reports.rs"]
mod made_up;

/// The task that tells the maintainer that the run goes round. By its name, for the tests only: flow knows no task.
const STUCK: &str = "stuck";

/// How many times a run comes to `stuck` before the maintainer stops it.
const PATIENCE: u32 = 5;

/// A workflow with its prompts, by task.
struct Loaded {
    name: String,
    workflow: Workflow,
    prompts: BTreeMap<String, Prompt>,
}

/// Reads the workflow of `folder`, with all its files.
fn load(name: String, folder: &Path) -> Loaded {
    let read = |file: &str| {
        let file = folder.join(file);

        fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
    };
    let workflow = Workflow::parse(&read("workflow.toml"));
    let workflow = workflow.unwrap_or_else(|problems| panic!("{}: {problems}", folder.display()));

    for file in workflow.agents.values().flat_map(|agent| &agent.system) {
        read(file);
    }

    let tasks = workflow.tasks.iter();
    let prompts = tasks
        .map(|(name, task)| {
            let prompt = Prompt::parse(&read(&task.prompt), &workflow);

            (
                name.clone(),
                prompt.unwrap_or_else(|problems| panic!("{}: {problems}", task.prompt)),
            )
        })
        .collect();

    Loaded {
        name,
        workflow,
        prompts,
    }
}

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

fn fixed(id: &str) -> Point {
    Point::Fixed {
        text: "x".to_owned(),
        id: id.to_owned(),
        detail: None,
    }
}

/// What a random run went through.
#[derive(Default)]
struct Walk {
    taken: BTreeSet<String>,
    /// The most tasks with the maintainer told nothing.
    quiet: u32,
}

/// Goes through a run, each report checked as a real one is.
fn walk(loaded: &Loaded, seed: u64, is_hard: bool) -> Walk {
    let Loaded {
        name,
        workflow,
        prompts,
    } = loaded;
    let mut draw = Draw(seed);
    let mut journal = Vec::new();
    let mut walk = Walk::default();
    let (mut state, mut head) = (workflow.first.clone(), 0);
    let (mut stuck, mut quiet) = (0, 0);

    while let Some(task) = &workflow.states[&state].task {
        prompts[task]
            .fill(workflow, &journal, &run())
            .unwrap_or_else(|error| panic!("{name}, seed {seed}: the prompt of {task}: {error}"));

        if task == STUCK {
            (stuck, quiet) = (stuck + 1, 0);

            if stuck > PATIENCE {
                break;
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

        let (id, to) = step(workflow, &state, &journal);

        walk.taken.insert(id);
        state = to;
    }

    walk
}

/// The number in the variable `name` of the environment.
fn number(name: &str) -> Option<u64> {
    let text = env::var(name).ok()?;

    Some(text.parse().expect("a number"))
}

#[test]
fn every_run_ends_or_is_stuck() {
    let seed = number("FLOW_SEED");
    let seeds = match seed {
        Some(seed) => seed..=seed,
        None => 1..=number("FLOW_RUNS").unwrap_or(40),
    };

    for (name, folder) in folders() {
        let loaded = load(name, &folder);
        let name = &loaded.name;
        let mut taken = BTreeSet::new();
        let (mut quiet, mut hard_quiet) = (0, 0);

        for seed in seeds.clone() {
            let (usual, hard) = (walk(&loaded, seed, false), walk(&loaded, seed, true));

            quiet = quiet.max(usual.quiet);
            hard_quiet = hard_quiet.max(hard.quiet);
            assert!(
                hard.quiet <= limit(name),
                "{name}, seed {seed}: {} tasks with the maintainer told nothing",
                hard.quiet
            );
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
