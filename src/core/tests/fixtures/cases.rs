//! The folders of the workflows that the tests of the workflows read, and the cases that each one gives in its
//! `cases.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use flow_api::{Outcome, Point, Severity};
use flow_core::journal::{Entry, What};
use flow_core::{Prompt, Workflow};
use serde::Deserialize;

use crate::made_up::{push, report, run};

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
    points: Vec<MadePoint>,
    sent: Option<String>,
    says: Option<String>,
}

/// A point: a `high` or a `low` finding with its id, which may name the one it finds `again` and give its `root`, or the
/// id of one `fixed`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MadePoint {
    high: Option<String>,
    low: Option<String>,
    again: Option<String>,
    root: Option<String>,
    fixed: Option<String>,
}

impl MadePoint {
    /// The point, or why it mixes kinds.
    fn point(&self) -> Result<Point, String> {
        let finding = |id: &String, severity| Point::Finding {
            text: "x".to_owned(),
            id: id.clone(),
            severity,
            r#where: "a.rs:1".to_owned(),
            detail: None,
            root: self.root.clone(),
            again: self.again.clone(),
        };
        let is_finding_only = self.again.is_some() || self.root.is_some();

        match (&self.high, &self.low, &self.fixed) {
            (Some(id), None, None) => Ok(finding(id, Severity::High)),
            (None, Some(id), None) => Ok(finding(id, Severity::Low)),
            (None, None, Some(id)) if !is_finding_only => Ok(Point::Fixed {
                text: "x".to_owned(),
                id: id.clone(),
                detail: None,
            }),
            _ => Err(format!(
                "a point is one of `high`, `low` and `fixed`, and only a finding has `again` and `root`: {self:?}"
            )),
        }
    }
}

impl Made {
    /// The entry, or why it mixes kinds: a case that says more than it makes would test something else.
    fn what(&self) -> Result<What, String> {
        let is_report = self.outcome.is_some() || self.head.is_some() || !self.points.is_empty();

        match (&self.task, &self.sent, &self.says) {
            (Some(task), None, None) => {
                let points = self.points.iter().map(MadePoint::point);

                Ok(report(
                    task,
                    self.outcome.unwrap_or(Outcome::Done),
                    self.head.unwrap_or(1),
                    points.collect::<Result<_, _>>()?,
                ))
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

/// The journal of `made`, or why an entry of it mixes kinds.
fn journal(made: &[Made]) -> Result<Vec<Entry>, String> {
    let mut journal = Vec::new();

    for made in made {
        push(&mut journal, made.what()?);
    }

    Ok(journal)
}

/// What `of` gives, alone: flow adds the words of the maintainer after a prompt, which are not its value.
fn value_of(of: &str, workflow: &Workflow, journal: &[Entry]) -> Result<String, String> {
    const END: &str = "\u{1}";

    let prompt = Prompt::parse(&format!("{{{{{of}}}}}{END}"), workflow)
        .map_err(|problems| problems.to_string())?;
    let filled = prompt
        .fill(workflow, journal, &run())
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

            let journal = match journal(&case.journal) {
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

            match workflow.next(state, &journal) {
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
            let text =
                journal(&value.journal).and_then(|journal| value_of(&value.of, workflow, &journal));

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
            let problems = journal(&checked.journal).and_then(|journal| {
                let What::Report { report } = checked.report.what()? else {
                    return Err("`report` is a report of `task`".to_owned());
                };

                match workflow.refusals(&report, &journal) {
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
