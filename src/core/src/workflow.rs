//! A workflow: its states, what each one sends, and the guards that choose the next.

mod agent;
mod expression;
mod loaded;
mod points;
mod prompt;
mod values;

use std::collections::{BTreeMap, BTreeSet};

use flow_api::{Report, WorkflowDetail, WorkflowLet, WorkflowState, WorkflowTransition};
use serde::Deserialize;
use toml::Spanned;

use crate::journal::Entry;
use crate::problems::{Finder, Problems};
use expression::{Checker, Lets};
use points::KindFile;
use values::Values;

pub use agent::{Agent, Cli, Effort, Task};
pub use expression::Expression;
pub use loaded::{LoadError, Loaded, find, list};
pub use points::{Form, Key, Kind, Points, QUESTION};
pub use prompt::{Facts, Prompt};
pub use values::EvalError;

/// A workflow, read from its file and checked: each name in it exists, and each expression compiles.
#[derive(Debug)]
pub struct Workflow {
    /// What it is for, in a sentence: the maintainer chooses by it.
    pub description: String,
    /// The state where a run starts.
    pub first: String,
    /// The agents, by name.
    pub agents: BTreeMap<String, Agent>,
    /// The tasks that the states send, by name.
    pub tasks: BTreeMap<String, Task>,
    /// The expressions that the guards and the prompts use by their name.
    pub lets: BTreeMap<String, Expression>,
    /// The checks of a report that comes, by name: each gives the problems that it finds.
    pub checks: BTreeMap<String, Expression>,
    /// The kinds of points that its reports tell.
    pub points: Points,
    /// The states, by name.
    pub states: BTreeMap<String, State>,
}

/// A state of a workflow.
#[derive(Debug)]
pub struct State {
    /// The name of the task sent when a run enters the state, or `None` for a state that ends the run.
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
    description: String,
    first: Spanned<String>,
    agents: BTreeMap<String, Agent>,
    tasks: BTreeMap<String, TaskFile>,
    #[serde(default, rename = "let")]
    lets: BTreeMap<String, Spanned<String>>,
    #[serde(default, rename = "check")]
    checks: BTreeMap<String, Spanned<String>>,
    #[serde(default)]
    points: BTreeMap<String, Spanned<KindFile>>,
    #[serde(rename = "state")]
    states: BTreeMap<String, Spanned<StateFile>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskFile {
    prompt: String,
    agent: Spanned<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StateFile {
    #[serde(rename = "do")]
    task: Option<Spanned<String>>,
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
        let points = Points::read(file.points, finder);
        let lets = compile_lets(file.lets, finder);
        let named: Lets<'_> = lets
            .iter()
            .map(|(name, (at, expression))| (name.as_str(), (*at, expression.as_ref())))
            .collect();
        let mut checker = Checker::new(named, &points);

        checker.check_lets(finder);

        let checks = file.checks.into_iter().filter_map(|(name, source)| {
            let at = source.span().start;
            let check = compile(source, finder)?;

            checker.check_check(at, &check, finder);
            Some((name, check))
        });
        let checks = checks.collect();
        let tasks = tasks(file.tasks, &file.agents, finder);
        let mut states = States {
            names: file.states.keys().cloned().collect(),
            tasks: &tasks,
            ids: BTreeSet::new(),
            checker,
        };

        states.check_target(&file.first, finder);

        // In the order of the file, so that an id taken twice is told at its second place.
        let mut files: Vec<_> = file.states.into_iter().collect();

        files.sort_by_key(|(_, state)| state.span().start);

        let states = files
            .into_iter()
            .map(|(name, state)| {
                let state = states.state(&name, state, finder);

                (name, state)
            })
            .collect();
        let lets = lets.into_iter();

        Self {
            description: file.description,
            first: file.first.into_inner(),
            agents: file.agents,
            lets: lets
                .filter_map(|(name, (_, expression))| Some((name, expression?)))
                .collect(),
            checks,
            points,
            states,
            tasks,
        }
    }

    /// What the page draws of the workflow, whose name is `name`.
    pub fn detail(&self, name: &str) -> WorkflowDetail {
        let states = self.states.iter().map(|(state_name, state)| {
            let agent = state
                .task
                .as_ref()
                .map(|task| self.tasks[task].agent.clone());
            let next = state.next.iter().map(|transition| WorkflowTransition {
                id: transition.id.clone(),
                guard: transition
                    .guard
                    .as_ref()
                    .map(|guard| guard.source().to_owned()),
                to: transition.to.clone(),
            });

            WorkflowState {
                name: state_name.clone(),
                task: state.task.clone(),
                agent,
                next: next.collect(),
            }
        });
        let lets = self.lets.iter().map(|(let_name, expression)| WorkflowLet {
            name: let_name.clone(),
            expression: expression.source().to_owned(),
        });

        WorkflowDetail {
            name: name.to_owned(),
            description: self.description.clone(),
            first: self.first.clone(),
            states: states.collect(),
            lets: lets.collect(),
        }
    }

    /// The transition that a run takes from `state`, once the task of the state is over and its report is the last of
    /// `journal`: the first one whose guard holds. `None` for a state that ends the run.
    ///
    /// # Errors
    ///
    /// When a guard tried before it cannot be evaluated, or gives neither true nor false.
    pub fn next<'a>(
        &'a self,
        state: &'a State,
        journal: &[Entry],
    ) -> Result<Option<&'a Transition>, EvalError> {
        let mut values = Values::new(&self.lets, journal);

        for transition in &state.next {
            let holds = match &transition.guard {
                Some(guard) => values.holds(guard)?,
                None => true,
            };

            if holds {
                return Ok(Some(transition));
            }
        }

        Ok(None)
    }

    /// The problems that the checks of the workflow find in `report`, which comes after `journal`, from each check
    /// that has a value, and the first check that has none: one that cannot be evaluated, or gives no list of texts.
    pub fn refusals(&self, report: &Report, journal: &[Entry]) -> (Vec<String>, Option<EvalError>) {
        let mut values = Values::before(&self.lets, journal, report);
        let (mut problems, mut no_value) = (Vec::new(), None);

        for check in self.checks.values() {
            match values.texts(check) {
                Ok(found) => problems.extend(found),
                Err(error) => {
                    no_value.get_or_insert(error);
                }
            }
        }

        (problems, no_value)
    }
}

/// What the check of a state needs to know of the others.
struct States<'a> {
    names: BTreeSet<String>,
    tasks: &'a BTreeMap<String, Task>,
    /// The ids of the transitions checked so far.
    ids: BTreeSet<String>,
    checker: Checker<'a>,
}

impl States<'_> {
    fn state(&mut self, name: &str, file: Spanned<StateFile>, finder: &mut Finder<'_>) -> State {
        let at = file.span().start;
        let StateFile { task, next } = file.into_inner();

        if task.is_some() == next.is_empty() {
            let problem = "must have both `do` and `next`, or none of them to end the run";

            finder.add(at, format!("the state {name:?} {problem}"));
        }

        if let Some(task) = &task
            && !self.tasks.contains_key(task.get_ref())
        {
            let problem = format!("the task {:?} does not exist", task.get_ref());

            finder.add(task.span().start, problem);
        }

        let count = next.len();
        let next = next.into_iter().enumerate();
        let next = next
            .map(|(i, line)| self.transition(line, i + 1 == count, finder))
            .collect();

        State {
            task: task.map(Spanned::into_inner),
            next,
        }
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

/// The tasks of `files`, each done by one of `agents`.
fn tasks(
    files: BTreeMap<String, TaskFile>,
    agents: &BTreeMap<String, Agent>,
    finder: &mut Finder<'_>,
) -> BTreeMap<String, Task> {
    let mut tasks = BTreeMap::new();

    for (name, TaskFile { prompt, agent }) in files {
        let at = agent.span().start;
        let agent = agent.into_inner();

        if !agents.contains_key(&agent) {
            finder.add(at, format!("the agent {agent:?} does not exist"));
        }

        tasks.insert(name, Task { prompt, agent });
    }

    tasks
}

/// The expressions of `[let]`, each with its place in the file. One that does not compile is there without its
/// expression: its name exists.
fn compile_lets(
    lets: BTreeMap<String, Spanned<String>>,
    finder: &mut Finder<'_>,
) -> BTreeMap<String, (usize, Option<Expression>)> {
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

    Expression::compile_at(at, source.into_inner(), finder)
}
