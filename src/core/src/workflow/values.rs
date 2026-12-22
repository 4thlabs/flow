//! The memory of a run, rebuilt from its journal, and the evaluation of the expressions on it.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fmt;
use std::sync::Arc;

use cel::extractors::{Arguments, This};
use cel::objects::{Key, Map};
use cel::{Context, ExecutionError, ResolveResult, Value};
use flow_api::{Point, Report};
use serde::Serialize;

use super::Workflow;
use super::expression::{ALL, LAST, LATEST, POINT, POINTS_OF, PREVIOUS, REPORT, RUN, SINCE};
use super::prompt::Facts;
use crate::journal::{Entry, MAINTAINER, What, is_finished};

/// Why an expression has no value. The workflow is wrong in a way that its reading does not see, such as a key that is
/// not there, read with no `has`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalError {
    /// The expression, as the workflow writes it.
    pub source: String,
    /// What is wrong.
    pub why: String,
}

/// The values that the expressions read, at one point of a run.
pub(super) struct Values<'a> {
    lets: &'a BTreeMap<String, super::Expression>,
    /// The values by name: those that flow gives, then each `let` once it is used.
    known: HashMap<&'a str, Value>,
}

/// A report as an expression sees it, with the `n` of its entry.
#[derive(Serialize)]
struct Numbered<'a> {
    n: i64,
    #[serde(flatten)]
    report: &'a Report,
    /// Whether it answers the question of an agent, and so led the run nowhere.
    #[serde(skip)]
    is_answer: bool,
}

/// A report that has not come, or a task that has none yet: the keys of a report, with `n` 0 and no point.
#[derive(Debug, Default, Serialize)]
struct Empty {
    n: i64,
    task: &'static str,
    outcome: &'static str,
    head: &'static str,
    summary: &'static str,
    points: [Point; 0],
}

/// The latest of nothing: an entry with `n` 0, which has the keys of a report and those of a message, all empty.
#[derive(Debug, Serialize)]
struct Nothing {
    #[serde(flatten)]
    report: Empty,
    from: &'static str,
    words: &'static str,
}

/// A message of the maintainer before the first: `n` 0, and no words.
#[derive(Debug, Serialize)]
struct Silence {
    n: i64,
    from: &'static str,
    words: &'static str,
}

/// What an entry of the journal is to the memory.
enum Remembered<'a> {
    Report(Numbered<'a>),
    Message(&'a Entry),
}

/// Where in a run the expressions are read.
pub(super) enum At<'r> {
    /// A guard, once the report of the task has come: it is the last of the journal.
    Guard,
    /// The prompt of a task, whose report has not come.
    Prompt,
    /// A check of `report`, which comes after the journal.
    Check(&'r Report),
}

impl<'a> Values<'a> {
    /// The values of a run of `workflow` whose journal is `journal`, for an expression read at `at`.
    pub(super) fn new(workflow: &'a Workflow, journal: &[Entry], at: At<'_>) -> Self {
        let remembered = remembered(journal);
        // An answer to the agent of a task is no step of the run: it is neither `report` nor `previous`.
        let mut reports = remembered.iter().filter_map(|entry| match entry {
            Remembered::Report(report) if !report.is_answer => Some(report),
            Remembered::Report(_) | Remembered::Message(_) => None,
        });
        // No report led the run to its state when the maintainer sent it there after the last one.
        let sent = journal
            .iter()
            .rev()
            .find(|entry| matches!(entry.what, What::Restart { .. }));
        let sent = sent.map_or(0, |entry| entry.n);
        let led =
            |report: Option<&Numbered<'_>>| report.filter(|report| report.n > sent).map(value_of);
        let (report, previous) = match at {
            At::Guard => (reports.next_back().map(value_of), led(reports.next_back())),
            At::Prompt => (None, led(reports.next_back())),
            At::Check(report) => {
                let n = journal.last().map_or(1, |entry| entry.n + 1);

                (
                    Some(value_of(Numbered {
                        n,
                        report,
                        is_answer: false,
                    })),
                    led(reports.next_back()),
                )
            }
        };
        let empty = || value_of(Empty::default());
        let known = HashMap::from([
            (REPORT, report.unwrap_or_else(empty)),
            (PREVIOUS, previous.unwrap_or_else(empty)),
            (LAST, last(workflow, &remembered)),
            (ALL, all(workflow, &remembered)),
        ]);

        Self {
            lets: &workflow.lets,
            known,
        }
    }

    /// Adds `run`, for a prompt.
    pub(super) fn with_run(mut self, run: &Facts) -> Self {
        self.known.insert(RUN, value_of(run));
        self
    }

    /// Whether `guard` holds.
    pub(super) fn holds(&mut self, guard: &super::Expression) -> Result<bool, EvalError> {
        match self.get(guard)? {
            Value::Bool(holds) => Ok(holds),
            _ => Err(EvalError {
                source: guard.source().to_owned(),
                why: "it gives neither true nor false".to_owned(),
            }),
        }
    }

    /// Whether `rule` holds for `point`.
    pub(super) fn holds_for(
        &mut self,
        rule: &super::Expression,
        point: &Point,
    ) -> Result<bool, EvalError> {
        // No `let` reads `point`: the one of an earlier rule cannot stay in a value that is kept.
        self.known.insert(POINT, value_of(point));
        self.holds(rule)
    }

    /// The value of `expression`. Those of the `let` that it uses come first: to CEL, a `let` is a variable.
    pub(super) fn get(&mut self, expression: &super::Expression) -> Result<Value, EvalError> {
        let program = expression.program();
        let mut context = Context::default();

        add_functions(&mut context);

        for name in program.references().variables() {
            if let Some(value) = self.named(name)? {
                context.add_variable_from_value(name, value);
            }
        }

        program.execute(&context).map_err(|error| EvalError {
            source: expression.source().to_owned(),
            why: error.to_string(),
        })
    }

    /// The value called `name`, or `None` when there is none.
    fn named(&mut self, name: &str) -> Result<Option<Value>, EvalError> {
        if let Some(value) = self.known.get(name) {
            return Ok(Some(value.clone()));
        }

        let Some((name, expression)) = self.lets.get_key_value(name) else {
            return Ok(None);
        };
        let value = self.get(expression)?;

        self.known.insert(name, value.clone());
        Ok(Some(value))
    }
}

/// What the memory takes of `journal`: the reports that a guard sees, those of a task that is done or had nothing to
/// do, and the messages of the maintainer.
fn remembered(journal: &[Entry]) -> Vec<Remembered<'_>> {
    let remembered = journal.iter().filter_map(|entry| match &entry.what {
        What::Report { report, answers } if is_finished(report.outcome) => {
            Some(Remembered::Report(Numbered {
                n: entry.n,
                report,
                is_answer: answers.is_some(),
            }))
        }
        What::Report { .. } => None,
        What::Message { .. } | What::Answer { .. } | What::Restart { .. } => {
            Some(Remembered::Message(entry))
        }
    });

    remembered.collect()
}

/// Whether `entry` is of `name`, a task of the workflow or the maintainer.
fn is_of(entry: &Remembered<'_>, name: &str) -> bool {
    match entry {
        Remembered::Report(numbered) => numbered.report.task == name,
        Remembered::Message(_) => name == MAINTAINER,
    }
}

fn value_of_remembered(entry: &Remembered<'_>) -> Value {
    match entry {
        Remembered::Report(numbered) => value_of(numbered),
        Remembered::Message(entry) => value_of(entry),
    }
}

/// `last`: for each task of `workflow`, and the maintainer, its last entry, or an empty one.
fn last(workflow: &Workflow, remembered: &[Remembered<'_>]) -> Value {
    let by_name = names(workflow).map(|name| {
        let found = remembered.iter().rev().find(|entry| is_of(entry, name));
        let value = match found {
            Some(entry) => value_of_remembered(entry),
            None if name == MAINTAINER => value_of(Silence {
                n: 0,
                from: MAINTAINER,
                words: "",
            }),
            None => value_of(Empty::default()),
        };

        (name.to_owned(), value)
    });

    map_of(by_name)
}

/// `all`: for each task of `workflow`, and the maintainer, its entries in order.
fn all(workflow: &Workflow, remembered: &[Remembered<'_>]) -> Value {
    let by_name = names(workflow).map(|name| {
        let entries = remembered.iter().filter(|entry| is_of(entry, name));
        let entries: Vec<Value> = entries.map(value_of_remembered).collect();

        (name.to_owned(), Value::List(Arc::new(entries)))
    });

    map_of(by_name)
}

/// The tasks of `workflow`, then the maintainer.
fn names(workflow: &Workflow) -> impl Iterator<Item = &str> {
    let tasks = workflow.tasks.keys().map(String::as_str);

    tasks.chain([MAINTAINER])
}

fn map_of(entries: impl Iterator<Item = (String, Value)>) -> Value {
    let map: HashMap<Key, Value> = entries
        .map(|(name, value)| (Key::String(Arc::new(name)), value))
        .collect();

    Value::Map(Map { map: Arc::new(map) })
}

/// Gives `context` the functions of the memory, which CEL does not have.
fn add_functions(context: &mut Context<'_, '_>) {
    let no_such = "CEL has no function of this name";

    context.add_function(POINTS_OF, points_of).expect(no_such);
    context.add_function(SINCE, since).expect(no_such);
    context.add_function(LATEST, latest).expect(no_such);
}

/// `r.points(kind)`: the points of the report `r` whose kind is `kind`, or those of each report of the list `r`, in
/// order.
fn points_of(This(reports): This<Value>, kind: Arc<String>) -> ResolveResult {
    let not_a_report = || ExecutionError::function_error(POINTS_OF, "it is not a report");
    let reports = match &reports {
        Value::List(reports) => reports.as_slice(),
        report => std::slice::from_ref(report),
    };
    let points_key = Key::String(Arc::new("points".to_owned()));
    let kind_key = Key::String(Arc::new("kind".to_owned()));
    let mut of_kind = Vec::new();

    for report in reports {
        let Value::Map(report) = report else {
            return Err(not_a_report());
        };
        let Some(Value::List(points)) = report.get(&points_key) else {
            return Err(not_a_report());
        };
        let points = points.iter().filter(|point| match point {
            Value::Map(point) => point.get(&kind_key) == Some(&Value::String(kind.clone())),
            _ => false,
        });

        of_kind.extend(points.cloned());
    }

    Ok(Value::List(Arc::new(of_kind)))
}

/// `xs.since(r)`: those of the reports or messages `xs` that came after `r`, a report or a message.
fn since(This(entries): This<Value>, after: Value) -> ResolveResult {
    let Value::List(entries) = entries else {
        return Err(not_an_entry(SINCE));
    };
    let after = n_of(&after, SINCE)?;
    let mut later = Vec::new();

    for entry in entries.iter() {
        if n_of(entry, SINCE)? > after {
            later.push(entry.clone());
        }
    }

    Ok(Value::List(Arc::new(later)))
}

/// `latest(a, b)`: the one of these reports or messages that came last, and the first of them when two have the same
/// `n`, as two empty ones do. A list gives each of its entries, and an empty one none: with no entry at all, it is an
/// empty one.
fn latest(Arguments(entries): Arguments) -> ResolveResult {
    let mut latest: Option<(i64, &Value)> = None;
    let entries = entries.iter().flat_map(|entry| match entry {
        Value::List(entries) => entries.iter().collect(),
        entry => vec![entry],
    });

    for entry in entries {
        let n = n_of(entry, LATEST)?;

        if latest.is_none_or(|(most, _)| n > most) {
            latest = Some((n, entry));
        }
    }

    let nothing = || {
        value_of(Nothing {
            report: Empty::default(),
            from: MAINTAINER,
            words: "",
        })
    };

    Ok(latest.map_or_else(nothing, |(_, entry)| entry.clone()))
}

/// The `n` of `entry`, a report or a message that `function` reads.
fn n_of(entry: &Value, function: &str) -> Result<i64, ExecutionError> {
    let Value::Map(map) = entry else {
        return Err(not_an_entry(function));
    };

    match map.get(&Key::String(Arc::new("n".to_owned()))) {
        Some(Value::Int(n)) => Ok(*n),
        _ => Err(not_an_entry(function)),
    }
}

fn not_an_entry(function: &str) -> ExecutionError {
    ExecutionError::function_error(function, "it reads reports or messages")
}

/// `data` as CEL reads it.
fn value_of(data: impl Serialize) -> Value {
    cel::to_value(data)
        .expect("the journal and the run hold only texts, numbers, lists and objects")
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` has no value: {}", self.source, self.why)
    }
}

impl Error for EvalError {}
