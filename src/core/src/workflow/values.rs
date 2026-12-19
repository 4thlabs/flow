//! The evaluation of the expressions on a journal.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fmt;

use cel::{Context, Value};
use flow_api::{Point, Report};
use serde::Serialize;

use super::expression::{Expression, JOURNAL, REPORT, REPORTS, RUN};
use super::prompt::Facts;
use crate::journal::{Entry, reports};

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
    lets: &'a BTreeMap<String, Expression>,
    /// The values by name: those that flow gives, then each `let` once it is used.
    known: HashMap<&'a str, Value>,
}

/// A report as a guard sees it.
#[derive(Serialize)]
struct Numbered<'a> {
    n: i64,
    #[serde(flatten)]
    report: &'a Report,
}

/// `report` before the first one: the keys of a report, with no task, no outcome and no point.
#[derive(Debug, Default, Serialize)]
struct Empty {
    n: i64,
    task: &'static str,
    outcome: &'static str,
    head: &'static str,
    summary: &'static str,
    points: [Point; 0],
}

impl<'a> Values<'a> {
    pub(super) fn new(lets: &'a BTreeMap<String, Expression>, journal: &[Entry]) -> Self {
        let numbered = numbered(journal);
        // Before the first report, as when the maintainer sends the run to a state then, `report` has no point.
        let report = match numbered.last() {
            Some(last) => value_of(last),
            None => value_of(Empty::default()),
        };

        Self::of(lets, journal, &numbered, report)
    }

    /// For the checks of `report`, which comes after `journal`: `journal` and `reports` hold what was there before it,
    /// whatever its outcome.
    pub(super) fn before(
        lets: &'a BTreeMap<String, Expression>,
        journal: &[Entry],
        report: &Report,
    ) -> Self {
        let n = journal.last().map_or(1, |entry| entry.n + 1);

        Self::of(
            lets,
            journal,
            &numbered(journal),
            value_of(Numbered { n, report }),
        )
    }

    fn of(
        lets: &'a BTreeMap<String, Expression>,
        journal: &[Entry],
        numbered: &[Numbered<'_>],
        report: Value,
    ) -> Self {
        let known = HashMap::from([
            (JOURNAL, value_of(journal)),
            (REPORTS, value_of(numbered)),
            (REPORT, report),
        ]);

        Self { lets, known }
    }

    /// Adds `run`, for a prompt.
    pub(super) fn with_run(mut self, run: &Facts) -> Self {
        self.known.insert(RUN, value_of(run));
        self
    }

    /// Whether `guard` holds.
    pub(super) fn holds(&mut self, guard: &Expression) -> Result<bool, EvalError> {
        match self.get(guard)? {
            Value::Bool(holds) => Ok(holds),
            _ => Err(EvalError {
                source: guard.source().to_owned(),
                why: "it gives neither true nor false".to_owned(),
            }),
        }
    }

    /// The texts that `check` gives: each problem that it finds.
    pub(super) fn texts(&mut self, check: &Expression) -> Result<Vec<String>, EvalError> {
        let no_texts = || EvalError {
            source: check.source().to_owned(),
            why: "it gives no list of texts".to_owned(),
        };

        let Value::List(items) = self.get(check)? else {
            return Err(no_texts());
        };

        let texts = items.iter().map(|item| match item {
            Value::String(text) => Ok(text.to_string()),
            _ => Err(no_texts()),
        });

        texts.collect()
    }

    /// The value of `expression`. Those of the `let` that it uses come first: to CEL, a `let` is a variable.
    pub(super) fn get(&mut self, expression: &Expression) -> Result<Value, EvalError> {
        let program = expression.program();
        let mut context = Context::default();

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

/// The reports of `journal` that a guard sees, each with the `n` of its entry.
fn numbered(journal: &[Entry]) -> Vec<Numbered<'_>> {
    let numbered = reports(journal).map(|(n, report)| Numbered { n, report });

    numbered.collect()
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
