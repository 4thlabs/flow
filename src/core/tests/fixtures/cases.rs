//! The folders of the workflows that the tests of the workflows read, and the cases that each one gives in its
//! `cases.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs};

use flow_api::{Outcome, Point, Severity};
use flow_core::journal::{Entry, What};
use flow_core::{Prompt, Workflow};
use serde::Deserialize;

use crate::made_up::{finding, push, report, run};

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
#[derive(Debug, Default, Deserialize)]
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

/// A point: a `high` or a `low` finding with its id, which may name the one it finds `again`, or the id of one `fixed`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MadePoint {
    high: Option<String>,
    low: Option<String>,
    again: Option<String>,
    fixed: Option<String>,
}

impl MadePoint {
    fn point(&self) -> Point {
        let again = self.again.as_deref();

        match (&self.high, &self.low, &self.fixed) {
            (Some(id), None, None) => finding(id, Severity::High, again),
            (None, Some(id), None) => finding(id, Severity::Low, again),
            (None, None, Some(id)) => Point::Fixed {
                text: "x".to_owned(),
                id: id.clone(),
                detail: None,
            },
            _ => panic!("a point is one of `high`, `low` and `fixed`: {self:?}"),
        }
    }
}

impl Made {
    fn what(&self) -> What {
        let words = self.says.clone().unwrap_or_default();

        match (&self.task, &self.sent) {
            (Some(task), None) => {
                let points = self.points.iter().map(MadePoint::point).collect();

                report(
                    task,
                    self.outcome.unwrap_or(Outcome::Done),
                    self.head.unwrap_or(1),
                    points,
                )
            }
            (None, Some(state)) => What::Restart {
                state: state.clone(),
                words,
            },
            (None, None) if self.says.is_some() => What::Message {
                to: "agent".to_owned(),
                words,
            },
            _ => panic!("an entry is one of `task`, `sent` and `says`: {self:?}"),
        }
    }
}

/// The journal of `made`.
fn journal(made: &[Made]) -> Vec<Entry> {
    let mut journal = Vec::new();

    for made in made {
        push(&mut journal, made.what());
    }

    journal
}

impl Cases {
    /// The cases in `folder`, or none when it has no `cases.toml`.
    pub fn open(folder: &Path) -> Self {
        let path = folder.join("cases.toml");

        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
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
            let journal = journal(&case.journal);
            let place = format!("{name}, case {} at {}", i + 1, case.state);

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
            let journal = journal(&value.journal);
            let place = format!("{name}, value {} of {}", i + 1, value.of);
            let filled = Prompt::parse(&format!("{{{{{}}}}}", value.of), workflow)
                .map_err(|problems| problems.to_string())
                .and_then(|prompt| {
                    prompt
                        .fill(workflow, &journal, &run())
                        .map_err(|error| error.to_string())
                });

            let text = match filled {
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

        wrong
    }
}
