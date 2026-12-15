//! A workflow: its states, what each one sends, and the guards that choose the next.

mod expression;

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use toml::Spanned;

use crate::problems::{Finder, Problems};
use expression::{Checker, Lets};

pub use expression::Expression;

/// A workflow, read from its file and checked: each name in it exists, and each expression compiles.
#[derive(Debug)]
pub struct Workflow {
    /// The state where a run starts.
    pub first: String,
    /// The expressions that the guards and the prompts use by their name.
    pub lets: BTreeMap<String, Expression>,
    /// The states, by name.
    pub states: BTreeMap<String, State>,
}

/// A state of a workflow.
#[derive(Debug)]
pub struct State {
    /// The task sent when a run enters the state, or `None` for a state that ends the run.
    pub task: Option<String>,
    /// The transitions, in the order they are tried. Only the last one has no guard, so one is always taken. There is
    /// none in a state that ends the run.
    pub next: Vec<Transition>,
}

/// A way out of a state.
#[derive(Debug)]
pub struct Transition {
    /// Its name, unique in the workflow.
    pub id: String,
    /// What must hold for it to be taken.
    pub guard: Option<Expression>,
    /// The state it goes to.
    pub to: String,
}

/// A workflow as its file writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkflowFile {
    first: Spanned<String>,
    #[serde(default, rename = "let")]
    lets: BTreeMap<String, Spanned<String>>,
    #[serde(rename = "state")]
    states: BTreeMap<String, Spanned<StateFile>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StateFile {
    #[serde(rename = "do")]
    task: Option<String>,
    #[serde(default)]
    next: Vec<Spanned<TransitionFile>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TransitionFile {
    id: String,
    #[serde(rename = "if")]
    guard: Option<Spanned<String>>,
    to: Spanned<String>,
}

impl Workflow {
    /// Reads a workflow from `text`, the content of its TOML file.
    ///
    /// # Errors
    ///
    /// Every wrong name and expression of the file. When its form is wrong, only the first problem of it: serde stops
    /// there.
    pub fn parse(text: &str) -> Result<Self, Problems> {
        let mut finder = Finder::new(text);

        match toml::from_str(text) {
            Ok(file) => {
                let workflow = Self::check(file, &mut finder);

                finder.finish(workflow)
            }
            Err(error) => {
                let at = error.span().map_or(0, |span| span.start);

                Err(finder.only(at, error.message()))
            }
        }
    }

    /// The workflow of `file`, whose problems go to `finder`.
    fn check(file: WorkflowFile, finder: &mut Finder<'_>) -> Self {
        let mut checker = Checker::new(compile_lets(file.lets, finder));

        checker.check_lets(finder);

        let mut states = States {
            names: file.states.keys().cloned().collect(),
            ids: BTreeSet::new(),
            checker,
        };

        states.check_target(&file.first, finder);

        // In the order of the file, so that an id taken twice is told at its second place.
        let mut files: Vec<_> = file.states.into_iter().collect();

        files.sort_by_key(|(_, state)| state.span().start);

        let read = files.into_iter().map(|(name, state)| {
            let state = states.state(&name, state, finder);

            (name, state)
        });

        Self {
            first: file.first.into_inner(),
            states: read.collect(),
            lets: states.checker.into_lets(),
        }
    }
}

/// What the check of a state needs to know of the others.
struct States {
    names: BTreeSet<String>,
    /// The ids of the transitions checked so far.
    ids: BTreeSet<String>,
    checker: Checker,
}

impl States {
    fn state(&mut self, name: &str, file: Spanned<StateFile>, finder: &mut Finder<'_>) -> State {
        let at = file.span().start;
        let StateFile { task, next } = file.into_inner();

        if task.is_some() == next.is_empty() {
            let problem = "must have both `do` and `next`, or none of them to end the run";

            finder.add(at, format!("the state {name:?} {problem}"));
        }

        let count = next.len();
        let next = next.into_iter().enumerate();
        let next = next
            .map(|(i, line)| self.transition(line, i + 1 == count, finder))
            .collect();

        State { task, next }
    }

    fn transition(
        &mut self,
        file: Spanned<TransitionFile>,
        is_last: bool,
        finder: &mut Finder<'_>,
    ) -> Transition {
        let at = file.span().start;
        let TransitionFile { id, guard, to } = file.into_inner();

        match (&guard, is_last) {
            (Some(_), true) => finder.add(at, "the last line of `next` must have no `if`"),
            (None, false) => {
                finder.add(at, "a line with no `if` must be the last one of `next`");
            }
            _ => {}
        }

        if !self.ids.insert(id.clone()) {
            finder.add(at, format!("the id {id:?} is already taken"));
        }

        self.check_target(&to, finder);

        Transition {
            id,
            guard: guard.and_then(|source| self.guard(source, finder)),
            to: to.into_inner(),
        }
    }

    fn guard(&mut self, source: Spanned<String>, finder: &mut Finder<'_>) -> Option<Expression> {
        let at = source.span().start;
        let guard = compile(source, finder)?;

        self.checker.check_guard(at, &guard, finder);
        Some(guard)
    }

    /// Refuses `target` when it is not a state.
    fn check_target(&self, target: &Spanned<String>, finder: &mut Finder<'_>) {
        let (at, state) = (target.span().start, target.get_ref());

        if !self.names.contains(state) {
            finder.add(at, format!("the state {state:?} does not exist"));
        }
    }
}

/// The expressions of `[let]`, each with its place in the file. One that does not compile is there without its
/// expression: its name exists.
fn compile_lets(lets: BTreeMap<String, Spanned<String>>, finder: &mut Finder<'_>) -> Lets {
    let mut compiled = BTreeMap::new();

    for (name, source) in lets {
        let at = source.span().start;

        if let Some(problem) = expression::refused_name(&name) {
            finder.add(at, format!("the let {name:?} {problem}"));
        }

        compiled.insert(name, (at, compile(source, finder)));
    }

    compiled
}

/// The expression `source`, or `None` when it does not compile.
fn compile(source: Spanned<String>, finder: &mut Finder<'_>) -> Option<Expression> {
    let at = source.span().start;
    let compiled = Expression::compile(source.into_inner());

    compiled
        .map_err(|problems| {
            for problem in problems {
                finder.add(at, format!("not a CEL expression: {problem}"));
            }
        })
        .ok()
}
