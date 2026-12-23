//! The folders of the workflows that the tests of the workflows read, and the cases that each one gives in its
//! `cases.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use flow_api::{Outcome, Point, Said};
use flow_core::journal::{Entry, What};
use flow_core::workflow::{Form, Points};
use flow_core::{Prompt, Workflow};
use serde::Deserialize;

use crate::made_up::{answer, push, report, run};

/// The folder of each workflow, by name: those of `FLOW_WORKFLOWS`, else of `workflows/`, or only the one of
/// `FLOW_WORKFLOW`. A workflow is a folder with a `workflow.toml`.
pub fn folders() -> BTreeMap<String, PathBuf> {
    let all = match env::var_os("FLOW_WORKFLOWS") {
        Some(all) => PathBuf::from(all),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../workflows"),
    };
    let only = env::var("FLOW_WORKFLOW").ok();
    let entries = fs::read_dir(&all).unwrap_or_else(|error| panic!("{}: {error}", all.display()));
    let folders: BTreeMap<_, _> = entries
        .map(|entry| entry.expect("an entry").path())
        .filter(|folder| folder.join("workflow.toml").is_file())
        .map(|folder| {
            let name = folder.file_name().expect("a name").to_string_lossy();

            (name.into_owned(), folder)
        })
        .filter(|(name, _)| only.as_ref().is_none_or(|only| only == name))
        .collect();

    assert!(
        !folders.is_empty(),
        "no workflow {only:?} in {}",
        all.display()
    );
    folders
}

/// What `cases.toml` gives of a workflow. With no file, it has no case, no task `stuck`, and does 100 tasks at most.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cases {
    /// The task that asks the maintainer what to do when the run goes round.
    pub stuck: Option<String>,
    /// The most tasks with the maintainer told nothing, when each finds something.
    #[serde(default = "most")]
    pub most: u32,
    /// The transitions taken in chosen cases.
    #[serde(default, rename = "case")]
    cases: Vec<Case>,
    /// What a `let` or an expression gives in chosen cases.
    #[serde(default, rename = "value")]
    values: Vec<Value>,
    /// What the checks of the workflow say of a report that comes, in chosen cases.
    #[serde(default, rename = "report")]
    reports: Vec<Checked>,
}

fn most() -> u32 {
    100
}

/// A state, the journal, and the transition that the run takes from there.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    state: String,
    journal: Vec<Made>,
    expect: String,
}

/// An expression, between `{{` and `}}` in a prompt, the journal, and the texts that it gives or does not give.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Value {
    of: String,
    journal: Vec<Made>,
    #[serde(default)]
    has: Vec<String>,
    #[serde(default)]
    lacks: Vec<String>,
}

/// The journal, a report that comes after it, and every problem that the checks of the workflow find in it, in their
/// order: none when it is taken.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checked {
    journal: Vec<Made>,
    report: Made,
    #[serde(default)]
    refused: Vec<String>,
}

/// An entry of the journal: a report of `task`, the maintainer sending the run to the state `sent`, or their words alone.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Made {
    task: Option<String>,
    outcome: Option<Outcome>,
    head: Option<u64>,
    #[serde(default)]
    points: Vec<Point>,
    /// The agent whose question the report answers: it is then no step of the run.
    answers: Option<String>,
    sent: Option<String>,
    says: Option<String>,
}

/// A point of a kind of the workflow, such as `{ kind = "finding", id = "F1", severity = "high" }`. A required key
/// left out takes `x`, `[]`, or the first of its values: a case gives only what it tests. A key of the form `id` stays
/// left out, for flow to give it, and so does a `ref <kind>`, which the case writes, as only it knows which point it
/// names: the kinds refuse it then.
fn point(made: &Point, points: &Points) -> Point {
    let mut point = made.clone();
    let Some(kind) = points.kinds().get(&point.kind) else {
        return point;
    };

    for (key, declared) in &kind.keys {
        let said = match &declared.form {
            _ if !declared.is_required || point.keys.contains_key(key) => continue,
            Form::Id | Form::Ref(_) => continue,
            Form::Text => Said::from("x"),
            Form::Texts | Form::Refs(_) => Said::Texts(Vec::new()),
            Form::OneOf(values) => Said::Text(values[0].clone()),
        };

        point.keys.insert(key.clone(), said);
    }

    point
}

impl Made {
    /// The entry, or why it mixes kinds: a case that says more than it makes would test something else. Its points
    /// are of the kinds of `workflow`, and it answers an agent that may ask its task.
    fn what(&self, workflow: &Workflow) -> Result<What, String> {
        let is_report = self.outcome.is_some()
            || self.head.is_some()
            || !self.points.is_empty()
            || self.answers.is_some();

        match (&self.task, &self.sent, &self.says) {
            (Some(task), None, None) => {
                let points = &workflow.points;
                let made: Vec<Point> = self.points.iter().map(|made| point(made, points)).collect();
                let mut problems = points.problems(&made);

                let outcome = self.outcome.unwrap_or(Outcome::Done);

                // flow keeps the answer with the report that ends the task asked, for an agent that may ask it.
                if let Some(asker) = &self.answers {
                    let mut tasks = workflow.tasks.values();

                    if !tasks.any(|of| of.agent == *asker && of.asks.contains_key(task)) {
                        problems.push(format!(
                            "`answers` names {asker:?}, which is the agent of no task that may ask {task}"
                        ));
                    }

                    if !matches!(outcome, Outcome::Done | Outcome::NothingToDo) {
                        problems.push(
                            "a report that `answers` is `done` or `nothing_to_do`".to_owned(),
                        );
                    }
                }

                if !problems.is_empty() {
                    return Err(problems.join("; "));
                }

                let made = report(task, outcome, self.head.unwrap_or(1), made);

                Ok(match &self.answers {
                    Some(asker) => answer(made, asker),
                    None => made,
                })
            }
            (None, Some(state), says) if !is_report => Ok(What::Restart {
                state: state.clone(),
                words: says.clone().unwrap_or_default(),
            }),
            (None, None, Some(says)) if !is_report => Ok(What::Message {
                to: "agent".to_owned(),
                words: says.clone(),
            }),
            _ => Err(format!(
                "an entry is a report of `task`, the run `sent` to a state with what it `says`, or what the \
                 maintainer `says` alone: {self:?}"
            )),
        }
    }
}

/// The journal of `made`, with the points of `workflow`, or why an entry of it is wrong. It is the journal as flow kept
/// it: an id that a point gives is taken as it is, and one left out is the one that flow would give. A `ref` or a
/// `refs` names a point of an entry before it, else the entry is wrong.
fn journal(made: &[Made], workflow: &Workflow) -> Result<Vec<Entry>, String> {
    let mut journal = Vec::new();

    for made in made {
        let mut what = made.what(workflow)?;

        if let What::Report { report, .. } = &mut what {
            // As `check`: a problem names a point as the case wrote it, before flow gives its id.
            let unknown = workflow.points.check_refs(report, &journal);

            // An id that the case gives is taken as it is: the case writes the journal as flow kept it.
            let _ = workflow.points.give_ids(report, &journal);

            if !unknown.is_empty() {
                return Err(unknown.join("; "));
            }
        }

        push(&mut journal, what);
    }

    Ok(journal)
}

/// What `of` gives, alone: flow adds the words of the maintainer after a prompt, which are not its value.
fn value_of(of: &str, workflow: &Workflow, journal: &[Entry]) -> Result<String, String> {
    const END: &str = "\u{1}";

    let prompt = Prompt::parse(&format!("{{{{{of}}}}}{END}"), workflow)
        .map_err(|problems| problems.to_string())?;
    let filled = prompt
        .fill(workflow, journal, &mut workflow.memory(), &run())
        .map_err(|error| error.to_string())?;
    let (value, _) = filled.split_once(END).expect("the prompt ends with END");

    Ok(value.to_owned())
}

impl Cases {
    /// The cases in `folder`, or none when it has no `cases.toml`.
    pub fn open(folder: &Path) -> Self {
        let path = folder.join("cases.toml");

        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            // What serde gives for what is left out: `most` is 100 then, not 0.
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => panic!("{}: {error}", path.display()),
        };

        Self::parse(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    /// The cases of `text`, in the form of `cases.toml`.
    ///
    /// # Errors
    ///
    /// When `text` is not of that form.
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// What goes wrong in the cases of `workflow`, one on each line, each with the workflow `name`, the state or the
    /// expression, and the number of the case.
    pub fn wrong(&self, name: &str, workflow: &Workflow) -> Vec<String> {
        let mut wrong = Vec::new();

        for (i, case) in self.cases.iter().enumerate() {
            let place = format!("{name}, case {} at {}", i + 1, case.state);

            let journal = match journal(&case.journal, workflow) {
                Ok(journal) => journal,
                Err(error) => {
                    wrong.push(format!("{place}: {error}"));
                    continue;
                }
            };

            let Some(state) = workflow.states.get(&case.state) else {
                wrong.push(format!("{place}: no such state"));
                continue;
            };

            match workflow.next(state, &journal, &mut workflow.memory()) {
                Ok(Some(taken)) if taken.id == case.expect => {}
                Ok(Some(taken)) => {
                    wrong.push(format!("{place}: takes {}, not {}", taken.id, case.expect))
                }
                Ok(None) => wrong.push(format!("{place}: ends the run, not {}", case.expect)),
                Err(error) => wrong.push(format!("{place}: {error}")),
            }
        }

        for (i, value) in self.values.iter().enumerate() {
            let place = format!("{name}, value {} of {}", i + 1, value.of);
            let text = journal(&value.journal, workflow)
                .and_then(|journal| value_of(&value.of, workflow, &journal));

            let text = match text {
                Ok(text) => text,
                Err(error) => {
                    wrong.push(format!("{place}: {error}"));
                    continue;
                }
            };

            for has in value.has.iter().filter(|has| !text.contains(has.as_str())) {
                wrong.push(format!("{place}: no {has} in {text}"));
            }

            for lacks in value
                .lacks
                .iter()
                .filter(|lacks| text.contains(lacks.as_str()))
            {
                wrong.push(format!("{place}: {lacks} in {text}"));
            }
        }

        for (i, checked) in self.reports.iter().enumerate() {
            let place = format!("{name}, report {}", i + 1);
            let problems = journal(&checked.journal, workflow).and_then(|journal| {
                let What::Report {
                    report: written, ..
                } = checked.report.what(workflow)?
                else {
                    return Err("`report` is a report of `task`".to_owned());
                };
                // As `check`: the problems name each point as the case wrote it, and the rules read it with its ids.
                let mut report = written.clone();
                let (_, mut unknown) = workflow.points.give_ids(&mut report, &journal);

                unknown.extend(workflow.points.check_refs(&written, &journal));

                if !unknown.is_empty() {
                    return Err(unknown.join("; "));
                }

                let refusals =
                    workflow.refusals(&report, &written.points, &journal, &mut workflow.memory());

                match refusals {
                    (problems, None) => Ok(problems),
                    (_, Some(error)) => Err(error.to_string()),
                }
            });

            match problems {
                Ok(problems) if problems == checked.refused => {}
                Ok(problems) => wrong.push(format!(
                    "{place}: refused with {problems:?}, not {:?}",
                    checked.refused
                )),
                Err(error) => wrong.push(format!("{place}: {error}")),
            }
        }

        wrong
    }
}
