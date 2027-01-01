//! A workflow: its states, what each one sends, and the guards that choose the next.

mod agent;
mod expression;
mod loaded;
mod memory;
mod points;
mod prompt;
mod values;

use std::collections::{BTreeMap, BTreeSet};

use flow_api::{
    Point, Report, WorkflowAgent, WorkflowAsk, WorkflowDetail, WorkflowKey, WorkflowLet,
    WorkflowPoint, WorkflowState, WorkflowTask, WorkflowTransition,
};
use serde::Deserialize;
use toml::Spanned;

use crate::journal::{Entry, MAINTAINER, is_over};
use crate::problems::{Finder, Problems};
use expression::{Checker, Lets};
use points::{CheckFile, KindFile};
use values::{At, Values};

pub use agent::{Agent, Cli, Effort, Task};
pub use expression::Expression;
pub use loaded::{LoadError, Loaded, find, list};
pub use memory::Memory;
pub use points::{Given, Key, Kind, Points, QUESTION, TO};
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
    /// The rules of the points of a report that comes, in the order of their kinds.
    pub checks: Vec<Check>,
    /// The kinds of points that its reports tell.
    pub points: Points,
    /// The states, by name.
    pub states: BTreeMap<String, State>,
}

/// A rule that each point of a kind must hold.
#[derive(Debug)]
pub struct Check {
    /// The kind of point.
    pub kind: String,
    /// What tells a point that does not hold it.
    pub message: String,
    /// The rule, which reads `point`.
    pub rule: Expression,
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
    tasks: BTreeMap<String, Spanned<TaskFile>>,
    #[serde(default, rename = "let")]
    lets: BTreeMap<String, Spanned<String>>,
    #[serde(default)]
    points: BTreeMap<String, Spanned<KindFile>>,
    #[serde(rename = "state")]
    states: BTreeMap<String, Spanned<StateFile>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskFile {
    prompt: Option<Spanned<String>>,
    agent: Option<Spanned<String>>,
    about: Option<Spanned<String>>,
    asks: Option<Spanned<BTreeMap<String, Spanned<u32>>>>,
    /// In place of all the others: the text that flow publishes.
    forge: Option<Spanned<String>>,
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
        let (points, checks) = Points::read(file.points, finder);
        let lets = compile_lets(file.lets, finder);
        let named: Lets<'_> = lets
            .iter()
            .map(|(name, (at, expression))| (name.as_str(), (*at, expression.as_ref())))
            .collect();
        let tasks = tasks(file.tasks, &file.agents, finder);
        let mut checker = Checker::new(named, &points, tasks.keys());

        checker.check_lets(finder);

        let checks = checks
            .into_iter()
            .filter_map(|check| compile_check(check, &mut checker, finder))
            .collect();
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
                .and_then(|task| self.tasks[task].agent.clone());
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
        let tasks = self.tasks.iter().map(|(task_name, task)| {
            let asks = task.asks.iter().map(|(asked, &times)| WorkflowAsk {
                task: asked.clone(),
                times,
            });

            WorkflowTask {
                name: task_name.clone(),
                agent: task.agent.clone(),
                asks: asks.collect(),
                about: task.about.clone(),
            }
        });
        let agents = self.agents.iter().map(|(agent_name, agent)| WorkflowAgent {
            name: agent_name.clone(),
            cli: agent.cli.to_string(),
            model: agent.model.clone(),
            effort: agent.effort.to_string(),
            stateless: agent.stateless,
        });
        let lets = self.lets.iter().map(|(let_name, expression)| WorkflowLet {
            name: let_name.clone(),
            expression: expression.source().to_owned(),
        });
        let kinds = self
            .points
            .kinds()
            .iter()
            .filter(|(kind, _)| *kind != QUESTION);
        let points = kinds.map(|(kind_name, kind)| WorkflowPoint {
            name: kind_name.clone(),
            about: kind.about.clone(),
            keys: kind
                .keys
                .iter()
                .map(|(key_name, key)| WorkflowKey {
                    name: key_name.clone(),
                    about: key.about.clone(),
                    required: key.is_required,
                    form: key.form.clone(),
                })
                .collect(),
        });

        WorkflowDetail {
            name: name.to_owned(),
            description: self.description.clone(),
            first: self.first.clone(),
            states: states.collect(),
            tasks: tasks.collect(),
            agents: agents.collect(),
            lets: lets.collect(),
            points: points.collect(),
        }
    }

    /// Whether the task `name` has no agent: flow publishes the work itself.
    pub fn is_published(&self, name: &str) -> bool {
        self.tasks
            .get(name)
            .is_some_and(|task| task.agent.is_none())
    }

    /// Whether `report` ends its task, and a guard sees it.
    pub(crate) fn is_over(&self, report: &Report) -> bool {
        is_over(report.outcome, self.is_published(&report.task))
    }

    /// The transition that a run takes from `state`, once the task of the state is over and its report is the last of
    /// `journal`: the first one whose guard holds. `None` for a state that ends the run. `memory` follows `journal` first:
    /// a [`Memory`] follows one journal of one workflow, and a shorter journal makes it start again.
    ///
    /// # Errors
    ///
    /// When a guard tried before it cannot be evaluated, or gives neither true nor false.
    pub fn next<'a>(
        &'a self,
        state: &'a State,
        journal: &[Entry],
        memory: &mut Memory,
    ) -> Result<Option<&'a Transition>, EvalError> {
        memory.follow(journal);

        let mut values = Values::new(self, memory, At::Guard);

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

    /// The points of `report`, which comes after `journal`, that have the `id` of another point of their kind or do not
    /// hold a rule of their kind, each with its message, and the first rule that has no value: one that cannot be
    /// evaluated, or gives neither true nor false. The rules read `report` with the ids that flow gave, and `written`
    /// is its points as the agent wrote them, which name each point in its problems: an id given for the check alone
    /// would be one that the agent cannot write back. `memory` follows `journal` first: a [`Memory`] follows one
    /// journal of one workflow, and a shorter journal makes it start again.
    pub fn refusals(
        &self,
        report: &Report,
        written: &[Point],
        journal: &[Entry],
        memory: &mut Memory,
    ) -> (Vec<String>, Option<EvalError>) {
        memory.follow(journal);

        let mut values = Values::new(self, memory, At::Check(report));
        let (mut problems, mut no_value) = (Vec::new(), None);

        for (i, point) in report.points.iter().enumerate() {
            let checks = self.checks.iter().filter(|check| check.kind == point.kind);

            // An id that flow gave is new, so no other point has it: the points as written tell the same.
            problems.extend(self.points.taken(i, written));

            for check in checks {
                match values.holds_for(&check.rule, point) {
                    Ok(true) => {}
                    Ok(false) => {
                        problems.push(format!(
                            "{}: {}",
                            self.points.place(i, &written[i]),
                            check.message
                        ));
                    }
                    Err(error) => {
                        no_value.get_or_insert(error);
                    }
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

/// The rule of `file`, checked by `checker`, or `None` when it does not compile.
fn compile_check(
    file: CheckFile,
    checker: &mut Checker<'_>,
    finder: &mut Finder<'_>,
) -> Option<Check> {
    let (kind, message, source) = file;
    let at = source.span().start;
    let rule = compile(source, finder)?;

    checker.check_rule(at, &rule, finder);
    Some(Check {
        kind,
        message,
        rule,
    })
}

/// The tasks of `files`, each done by one of `agents`, and asking those that it names, or published by flow.
fn tasks(
    files: BTreeMap<String, Spanned<TaskFile>>,
    agents: &BTreeMap<String, Agent>,
    finder: &mut Finder<'_>,
) -> BTreeMap<String, Task> {
    let mut tasks = BTreeMap::new();
    let mut asked = Vec::new();
    let mut abouts = Vec::new();

    for (name, file) in files {
        let whole = file.span().start;
        let mut file = file.into_inner();

        if let Some(text) = file.forge.take() {
            check_name(&name, text.span().start, finder);
            tasks.insert(name.clone(), published(&name, text, &file, finder));
            continue;
        }

        let missing = match (&file.prompt, &file.agent) {
            (None, _) => Some("prompt"),
            (_, None) => Some("agent"),
            _ => None,
        };

        if let Some(missing) = missing {
            let problem = "a task has both `prompt` and `agent`, or `forge` alone";

            finder.add(
                whole,
                format!("the task {name:?} has no `{missing}`: {problem}"),
            );
        }

        let at = file
            .agent
            .as_ref()
            .map_or(whole, |agent| agent.span().start);
        let agent = file.agent.map(Spanned::into_inner);

        if let Some(agent) = &agent
            && !agents.contains_key(agent)
        {
            finder.add(at, format!("the agent {agent:?} does not exist"));
        }

        check_name(&name, at, finder);

        let mut most = BTreeMap::new();

        for (to, times) in file.asks.map(Spanned::into_inner).unwrap_or_default() {
            let at = times.span().start;
            let times = times.into_inner();

            if times == 0 {
                finder.add(at, format!("{name:?} asks {to:?} 0 times: leave it out"));
            }

            asked.push((name.clone(), to.clone(), at));
            most.insert(to, times);
        }

        let about = file.about.map(|about| {
            let at = about.span().start;
            let about = about.into_inner();

            if about.trim().is_empty() {
                finder.add(
                    at,
                    format!("the `about` of {name:?} is empty: leave it out"),
                );
            }

            abouts.push((name.clone(), at));
            about
        });
        // What is missing is told already: the task is there all the same, for what names it.
        let task = Task {
            prompt: file.prompt.map(Spanned::into_inner).unwrap_or_default(),
            agent: Some(agent.unwrap_or_default()),
            about,
            asks: most,
        };

        tasks.insert(name, task);
    }

    // Only an agent that may ask a task reads its `about`.
    for (name, at) in abouts {
        if !asked.iter().any(|(_, to, _)| *to == name) {
            finder.add(
                at,
                format!("the task {name:?} has `about`, but no task asks it: leave it out"),
            );
        }
    }

    for (name, to, at) in asked {
        let Some(task) = tasks.get(&to) else {
            finder.add(
                at,
                format!("the task {to:?}, which {name:?} asks, does not exist"),
            );
            continue;
        };

        if task.agent.is_none() {
            finder.add(
                at,
                format!("the task {to:?}, which {name:?} asks, has no agent to answer"),
            );
            continue;
        }

        // Its answer goes back to the one that asked: a task that is asked asks nobody but the maintainer.
        if !task.asks.is_empty() {
            finder.add(
                at,
                format!("the task {to:?}, which {name:?} asks, asks another one itself"),
            );
        }

        // The agent would ask itself, and wait for its own answer.
        if task.agent == tasks[&name].agent {
            finder.add(
                at,
                format!("the task {to:?}, which {name:?} asks, has its agent"),
            );
        }
    }

    tasks
}

/// Refuses `name` as the name of a task, when it is the one of the user in the memory.
fn check_name(name: &str, at: usize, finder: &mut Finder<'_>) {
    if name == MAINTAINER {
        finder.add(
            at,
            format!("a task cannot be called {MAINTAINER:?}: `last.{MAINTAINER}` is theirs"),
        );
    }
}

/// The task `name` of `file`, which flow does by publishing `text`: what an agent would read has no place in it.
fn published(name: &str, text: Spanned<String>, file: &TaskFile, finder: &mut Finder<'_>) -> Task {
    let places = [
        ("prompt", file.prompt.as_ref().map(Spanned::span)),
        ("agent", file.agent.as_ref().map(Spanned::span)),
        ("about", file.about.as_ref().map(Spanned::span)),
        ("asks", file.asks.as_ref().map(Spanned::span)),
    ];

    for (key, place) in places {
        if let Some(place) = place {
            finder.add(
                place.start,
                format!("the task {name:?} has `forge`, so no agent does it: leave `{key}` out"),
            );
        }
    }

    Task {
        prompt: text.into_inner(),
        agent: None,
        about: None,
        asks: BTreeMap::new(),
    }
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
