//! The evaluation of the expressions on the memory of a run.

use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::fmt;
use std::sync::Arc;

use cel::extractors::{Arguments, This};
use cel::objects::Key;
use cel::{Context, ExecutionError, ResolveResult, Value};
use flow_api::{Point, Report};
use serde::Serialize;

use super::Workflow;
use super::expression::{LATEST, POINT, POINTS_OF, PREVIOUS, REPORT, RUN, SINCE};
use super::memory::{Empty, Memory, value_of};
use super::prompt::Facts;
use crate::journal::MAINTAINER;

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
    /// The `let` that are computed, and so in `context`.
    computed: HashSet<&'a str>,
    /// The values by name: `all` and `last`, lent by the memory, then those that flow gives, then each `let` once it
    /// is used.
    context: Context<'a, 'a>,
}

/// The latest of nothing: an entry with `n` 0, which has the keys of a report and those of a message, all empty.
#[derive(Debug, Serialize)]
struct Nothing {
    #[serde(flatten)]
    report: Empty,
    from: &'static str,
    words: &'static str,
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
    /// The values of a run of `workflow` whose memory is `memory`, for an expression read at `at`.
    pub(super) fn new(workflow: &'a Workflow, memory: &'a Memory, at: At<'_>) -> Self {
        let (report, previous) = memory.report_and_previous(&at);
        let empty = || value_of(Empty::default());
        let mut context = Context::default();

        add_functions(&mut context);
        context.set_variable_resolver(memory);
        context.add_variable_from_value(REPORT, report.unwrap_or_else(empty));
        context.add_variable_from_value(PREVIOUS, previous.unwrap_or_else(empty));

        Self {
            lets: &workflow.lets,
            computed: HashSet::new(),
            context,
        }
    }

    /// Adds `run`, for a prompt.
    pub(super) fn with_run(mut self, run: &Facts) -> Self {
        self.context.add_variable_from_value(RUN, value_of(run));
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
        self.context.add_variable_from_value(POINT, value_of(point));
        self.holds(rule)
    }

    /// The value of `expression`. Those of the `let` that it uses come first: to CEL, a `let` is a variable.
    pub(super) fn get(&mut self, expression: &super::Expression) -> Result<Value, EvalError> {
        let program = expression.program();

        for name in program.references().variables() {
            self.compute(name)?;
        }

        program.execute(&self.context).map_err(|error| EvalError {
            source: expression.source().to_owned(),
            why: error.to_string(),
        })
    }

    /// Puts in the context the value of the `let` called `name`, unless it is there already or `name` is no `let`.
    fn compute(&mut self, name: &str) -> Result<(), EvalError> {
        let Some((name, expression)) = self.lets.get_key_value(name) else {
            return Ok(());
        };

        if self.computed.contains(name.as_str()) {
            return Ok(());
        }

        let value = self.get(expression)?;

        self.context.add_variable_from_value(name.as_str(), value);
        self.computed.insert(name);
        Ok(())
    }
}

/// Gives `context` the functions of the memory, which CEL does not have.
fn add_functions(context: &mut Context<'_, '_>) {
    let no_such = "CEL has no function of this name";

    context.add_function(POINTS_OF, points_of).expect(no_such);
    context.add_function(SINCE, since).expect(no_such);
    context.add_function(LATEST, latest).expect(no_such);
}

/// `r.points('a', 'b')`: the points of the report `r` whose kind is one of these, or those of each report of the list
/// `r`, in the order of the journal: report by report, and in each its own order. With no kind, all of them.
fn points_of(This(reports): This<Value>, Arguments(kinds): Arguments) -> ResolveResult {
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
            Value::Map(point) => {
                kinds.is_empty()
                    || point
                        .get(&kind_key)
                        .is_some_and(|kind| kinds.contains(kind))
            }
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

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` has no value: {}", self.source, self.why)
    }
}

impl Error for EvalError {}
