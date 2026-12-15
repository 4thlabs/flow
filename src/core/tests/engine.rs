//! Takes the transitions of a workflow: those of chosen cases, then those of whole random runs of `ultra`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::{env, fs};

use Outcome::{Done, NothingToDo};
use Severity::{High, Low};
use flow_api::{Outcome, Point, Report, Severity};
use flow_core::journal::{Entry, MAINTAINER, What, reports};
use flow_core::workflow::Run;
use flow_core::{Prompt, Workflow, check};
use workflows::{TRANSLATION, ULTRA, parse, ultra};

#[path = "fixtures/workflows.rs"]
mod workflows;

fn finding(id: &str, severity: Severity, again: Option<&str>) -> Point {
    Point::Finding {
        text: "x".to_owned(),
        id: id.to_owned(),
        severity,
        r#where: "a.rs:1".to_owned(),
        detail: None,
        again: again.map(str::to_owned),
    }
}

fn fixed(id: &str) -> Point {
    Point::Fixed {
        text: "x".to_owned(),
        id: id.to_owned(),
        detail: None,
    }
}

fn report(task: &str, outcome: Outcome, head: u64, points: Vec<Point>) -> What {
    What::Report {
        report: Report {
            task: task.to_owned(),
            outcome,
            head: head.to_string(),
            summary: "x".to_owned(),
            points,
        },
    }
}

/// The maintainer speaks first.
fn words() -> What {
    What::Message {
        to: "dev".to_owned(),
        words: "x".to_owned(),
    }
}

fn push(journal: &mut Vec<Entry>, what: What) {
    let from = match what {
        What::Report { .. } => "agent",
        _ => MAINTAINER,
    };

    journal.push(Entry {
        n: journal.len() as i64 + 1,
        from: from.to_owned(),
        what,
    });
}

/// The transition that `workflow` takes from `state`: its id, and where it goes.
fn step(workflow: &Workflow, state: &str, journal: &[Entry]) -> (String, String) {
    let next = workflow.next(&workflow.states[state], journal);
    let next = next.unwrap_or_else(|error| panic!("{state}: {error}"));
    let taken = next.expect("the state does not end the run");

    (taken.id.clone(), taken.to.clone())
}

fn run() -> Run {
    Run {
        repo: "4thlabs/flow".to_owned(),
        subject: "12".to_owned(),
        worktree: "/w/issue-12".to_owned(),
        branch: "issue-12".to_owned(),
        head: "abc".to_owned(),
        scratch: "/tmp/s".to_owned(),
        language: "French".to_owned(),
    }
}

/// The prompt of each task of `workflow`, which is `ultra`.
fn prompts(workflow: &Workflow) -> BTreeMap<&str, Prompt> {
    let tasks = workflow.tasks.iter();

    tasks
        .map(|(name, task)| {
            let file = Path::new(ULTRA).join(&task.prompt);
            let text = fs::read_to_string(&file).unwrap_or_else(|error| panic!("{name}: {error}"));
            let prompt = Prompt::parse(&text, workflow);

            (
                name.as_str(),
                prompt.unwrap_or_else(|problems| panic!("{name}: {problems}")),
            )
        })
        .collect()
}

/// `text` filled as a prompt.
fn fill(workflow: &Workflow, text: &str, journal: &[Entry]) -> String {
    let prompt = Prompt::parse(text, workflow).unwrap_or_else(|problems| panic!("{problems}"));

    prompt
        .fill(workflow, journal, &run())
        .unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn each_case_takes_its_transition() {
    let high = || vec![finding("F1", High, None)];
    let low = || vec![finding("F9", Low, None)];
    let again = |id| vec![finding(id, High, Some("F1"))];
    let code = |outcome| report("code", outcome, 1, vec![]);
    let review = |points| report("review", Done, 1, points);
    let pr = |points| report("pr", Done, 1, points);
    let merge = |points| report("merge", Done, 1, points);
    let fix = |head| report("fix", Done, head, vec![]);
    let study = || report("study", Done, 2, vec![]);
    let workflow = parse(ultra());

    for (state, what, expected) in [
        ("Dev", vec![code(Done)], "D1"),
        ("Dev", vec![code(NothingToDo)], "D2"),
        ("Review", vec![review(vec![])], "R1"),
        ("Review", vec![review(low())], "R1"),
        ("Review", vec![review(high())], "R5"),
        ("Review", vec![review([low(), high()].concat())], "R5"),
        (
            "Review",
            vec![
                review(high()),
                fix(2),
                review(high()),
                fix(2),
                review(low()),
            ],
            "R1",
        ),
        (
            "Review",
            vec![
                review(high()),
                fix(2),
                review(vec![finding("F2", High, None)]),
            ],
            "R5",
        ),
        (
            "Review",
            vec![review(high()), fix(2), review(again("F2"))],
            "R3",
        ),
        (
            "Review",
            vec![
                review(high()),
                review(again("F2")),
                study(),
                review(again("F3")),
            ],
            "R4",
        ),
        (
            "Review",
            vec![review(high()), review(low()), review(again("F3"))],
            "R2",
        ),
        ("Fix", vec![review(high()), fix(1)], "F0"),
        (
            "Fix",
            vec![review(vec![]), pr(low()), words(), merge(low()), fix(1)],
            "F0",
        ),
        ("Fix", vec![review(vec![]), pr(low()), fix(2)], "F1"),
        ("Fix", vec![words(), review(low()), fix(2)], "F1"),
        ("Fix", vec![review(high()), fix(2)], "F2"),
        (
            "Fix",
            vec![review(vec![]), words(), pr(low()), fix(2)],
            "F2",
        ),
        (
            "Fix",
            vec![review(vec![]), pr(vec![]), words(), merge(low()), fix(2)],
            "F2",
        ),
        (
            "Fix",
            vec![review(high()), review(high()), review(high()), fix(2)],
            "F3",
        ),
        ("PR", vec![review(vec![]), pr(vec![])], "P5"),
        ("PR", vec![review(vec![]), pr(high())], "P1"),
        (
            "PR",
            vec![
                review(vec![]),
                pr(high()),
                pr(high()),
                pr(high()),
                pr(high()),
            ],
            "P3",
        ),
        ("Merge", vec![merge(vec![])], "M1"),
        ("Merge", vec![report("merge", NothingToDo, 1, vec![])], "M2"),
        ("Merge", vec![words(), merge(high())], "M3"),
    ] {
        let mut journal = Vec::new();

        if state != "Dev" {
            push(&mut journal, code(Done));
        }

        for what in what {
            push(&mut journal, what);
        }

        assert_eq!(
            step(&workflow, state, &journal).0,
            expected,
            "{state}: {journal:#?}"
        );
    }
}

#[test]
fn another_workflow_takes_its_own_transitions() {
    let workflow = parse(TRANSLATION);
    let mut journal = Vec::new();

    push(&mut journal, report("translate", Done, 1, vec![]));
    assert_eq!(step(&workflow, "Draft", &journal).1, "Proofread");

    push(
        &mut journal,
        report("proofread", Done, 1, vec![finding("F1", Low, None)]),
    );
    assert_eq!(step(&workflow, "Proofread", &journal).1, "Draft");

    push(&mut journal, report("proofread", Done, 1, vec![]));
    assert_eq!(step(&workflow, "Proofread", &journal).1, "Published");

    let end = workflow.next(&workflow.states["Published"], &journal);

    assert!(end.expect("no guard").is_none());
}

#[test]
fn a_guard_with_no_value_is_told() {
    for (guard, expected) in [
        (
            "report.points.exists(p, p.again == 'F1')",
            "`report.points.exists(p, p.again == 'F1')` has no value: No such key: again",
        ),
        (
            "wrong[0].id == 'F1'",
            "`wrong[0].id == 'F1'` has no value: Index out of bounds: Int(0)",
        ),
        (
            "dyn(1)",
            "`dyn(1)` has no value: it gives neither true nor false",
        ),
    ] {
        let workflow = parse(&TRANSLATION.replace("size(wrong) > 0 && size(reports) < 10", guard));
        let point = Point::FollowUp {
            text: "x".to_owned(),
            r#where: "a.rs:1".to_owned(),
            detail: None,
        };
        let mut journal = Vec::new();

        push(&mut journal, report("proofread", Done, 1, vec![point]));

        let error = workflow
            .next(&workflow.states["Proofread"], &journal)
            .expect_err(guard);

        assert_eq!(error.to_string(), expected);
    }
}

#[test]
fn a_prompt_is_filled() {
    let workflow = parse(ultra());
    let mut journal = Vec::new();
    let trap = Point::FollowUp {
        text: "a {{run.branch}} trap".to_owned(),
        r#where: "a.rs:1".to_owned(),
        detail: None,
    };

    push(&mut journal, report("code", Done, 1, vec![]));
    push(
        &mut journal,
        report("review", Done, 1, vec![finding("F1", Low, None), trap]),
    );

    for (prompt, expected) in [
        ("no value", "no value"),
        (
            "Fix #{{run.subject}} on {{ run.branch }}.",
            "Fix #12 on issue-12.",
        ),
        ("{{size(to_fix)}}{{report.task}}", "1review"),
        (
            "{{to_fix}}",
            r#"[{"id":"F1","kind":"finding","severity":"low","text":"x","where":"a.rs:1"}]"#,
        ),
        ("{{report.points[1].text}}", "a {{run.branch}} trap"),
        ("{{'{{'}} }}", "{{ }}"),
    ] {
        assert_eq!(fill(&workflow, prompt, &journal), expected, "{prompt}");
    }
}

#[test]
fn a_wrong_prompt_is_refused() {
    let workflow = parse(ultra());

    for (prompt, expected) in [
        (
            "a\n{{nobody}}",
            "2: \"nobody\" is not a let, nor a name that flow gives",
        ),
        (
            "{{run.brnch}}\n{{report.hed}}",
            "1: run has no key \"brnch\"\n2: a report has no key \"hed\"",
        ),
        ("a\n\n{{run.branch", "3: `{{` with no `}}`"),
    ] {
        let problems = Prompt::parse(prompt, &workflow).expect_err(prompt);

        assert_eq!(problems.to_string(), expected);
    }

    Prompt::parse("{{}}", &workflow).expect_err("no expression");
}

/// A prompt can be sent before the first report: it must not read the last one.
#[test]
fn a_prompt_with_no_report_yet_is_told() {
    let workflow = parse(ultra());

    assert_eq!(fill(&workflow, "{{to_fix}} {{said}}", &[]), "[] []");

    let prompt = Prompt::parse("{{report.task}}", &workflow).expect("it is right");
    let error = prompt.fill(&workflow, &[], &run()).expect_err("no report");

    assert_eq!(
        error.to_string(),
        "`report.task` has no value: Undeclared reference to 'report'"
    );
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

/// How many times a run comes to the task `stuck` before the maintainer stops it.
const STUCK: u32 = 5;

/// What a random run went through.
#[derive(Default)]
struct Walk {
    taken: BTreeSet<String>,
    /// The most tasks between two `stuck`.
    quiet: u32,
}

/// Goes through a run of `ultra`, with the reports of made-up agents, each one checked as a real one is. When
/// `is_hard`, every look at the code finds something to fix.
fn walk(workflow: &Workflow, prompts: &BTreeMap<&str, Prompt>, seed: u64, is_hard: bool) -> Walk {
    let mut draw = Draw(seed);
    let mut journal = Vec::new();
    let mut walk = Walk::default();
    let (mut state, mut head, mut ids) = (workflow.first.clone(), 0, 0);
    let (mut stuck, mut quiet) = (0, 0);

    while let Some(task) = &workflow.states[&state].task {
        prompts[task.as_str()]
            .fill(workflow, &journal, &run())
            .unwrap_or_else(|error| panic!("seed {seed}: the prompt of {task}: {error}"));

        // `stuck` tells the maintainer: only the other tasks are counted.
        quiet += u32::from(task != "stuck");
        walk.quiet = walk.quiet.max(quiet);
        assert!(
            quiet < 100,
            "seed {seed}: the run goes round, with nobody told"
        );

        if task == "stuck" {
            (stuck, quiet) = (stuck + 1, 0);

            if stuck > STUCK {
                break;
            }

            push(
                &mut journal,
                What::Answer {
                    answers: "general-purpose".to_owned(),
                    words: "x".to_owned(),
                },
            );
        }

        let mut outcome = Done;
        let mut points = Vec::new();

        match task.as_str() {
            "code" => {
                head += 1;

                if !is_hard && draw.under(10) == 0 {
                    outcome = NothingToDo;
                }
            }
            "fix" => {
                let to_fix = fill(workflow, "{{to_fix}}", &journal);
                let to_fix: Vec<Point> = serde_json::from_str(&to_fix).expect("points");

                for point in to_fix {
                    if let Point::Finding { id, .. } = point {
                        points.push(fixed(&id));
                    }
                }

                head += u64::from(draw.under(10) < 8);
            }
            "review" | "pr" | "merge" => {
                let count = match (is_hard, task.as_str()) {
                    (true, _) => 1,
                    (false, "merge") => draw.under(4) / 3,
                    (false, _) => draw.under(3),
                };

                for _ in 0..count {
                    ids += 1;
                    points.push(random_finding(&format!("F{ids}"), &journal, &mut draw));
                }

                if task == "merge" && points.is_empty() && draw.under(5) == 0 {
                    outcome = NothingToDo;
                }
            }
            _ => {}
        }

        if draw.under(12) == 0 {
            push(&mut journal, words());
        }

        let what = report(task, outcome, head, points);
        if let What::Report { report } = &what {
            let checked = check(report, task, &head.to_string(), &journal);

            checked.unwrap_or_else(|refused| panic!("seed {seed}: {refused}"));
        }

        push(&mut journal, what);

        let (id, to) = step(workflow, &state, &journal);

        walk.taken.insert(id);
        state = to;
    }

    walk
}

/// A finding called `id`, often of the type of an earlier one when it is high.
fn random_finding(id: &str, journal: &[Entry], draw: &mut Draw) -> Point {
    if draw.under(2) == 0 {
        return finding(id, Low, None);
    }

    let points = reports(journal).flat_map(|(_, report)| &report.points);
    let earlier: Vec<&str> = points
        .filter_map(|point| match point {
            Point::Finding {
                id, severity: High, ..
            } => Some(id.as_str()),
            _ => None,
        })
        .collect();

    if earlier.is_empty() || draw.under(10) >= 7 {
        return finding(id, High, None);
    }

    let again = earlier[draw.under(earlier.len() as u64) as usize];

    finding(id, High, Some(again))
}

/// The number in the variable `name` of the environment.
fn number(name: &str) -> Option<u64> {
    let text = env::var(name).ok()?;

    Some(text.parse().expect("a number"))
}

/// `FLOW_RUNS=8000` goes through more runs, best with `--release`, and `FLOW_SEED=<seed>` only through the one of a
/// failure.
#[test]
fn every_random_run_ends_or_is_stuck() {
    let workflow = parse(ultra());
    let prompts = prompts(&workflow);
    let seed = number("FLOW_SEED");
    let seeds = match seed {
        Some(seed) => seed..=seed,
        None => 1..=number("FLOW_RUNS").unwrap_or(40),
    };
    let mut taken = BTreeSet::new();

    for seed in seeds {
        taken.extend(walk(&workflow, &prompts, seed, false).taken);

        let hard = walk(&workflow, &prompts, seed, true);

        assert!(
            hard.quiet <= 25,
            "seed {seed}: {} tasks between two `stuck`",
            hard.quiet
        );
        taken.extend(hard.taken);
    }

    let all = workflow.states.values().flat_map(|state| &state.next);
    let never: Vec<&str> = all
        .map(|transition| transition.id.as_str())
        .filter(|id| !taken.contains(*id))
        .collect();

    assert!(seed.is_some() || never.is_empty(), "never taken: {never:?}");
}
