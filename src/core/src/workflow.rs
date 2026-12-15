//! A workflow: its states, what each one sends, and the guards that choose the next.

mod expression;
mod table;

use std::collections::{BTreeMap, BTreeSet};

use toml::de::DeTable;

use crate::problems::{Finder, Problems};
use expression::Checker;
use table::{Entry, Table};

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
#[derive(Debug, Default)]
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

/// A name that must be a state, and its place in the file.
type Target = (usize, String);

impl Workflow {
    /// Reads a workflow from `text`, the content of its TOML file.
    ///
    /// # Errors
    ///
    /// Every problem of the file. When it is not TOML, only what makes it so.
    pub fn parse(text: &str) -> Result<Self, Problems> {
        let mut finder = Finder::new(text);
        let (root, errors) = DeTable::parse_recoverable(text);

        for error in &errors {
            let at = error.span().map_or(0, |span| span.start);

            finder.add(at, error.message().replace('\n', " "));
        }

        let root = Table::root(root.into_inner());
        let empty = Self {
            first: String::new(),
            lets: BTreeMap::new(),
            states: BTreeMap::new(),
        };

        if !errors.is_empty() {
            return finder.finish(empty);
        }

        let workflow = Self::read(root, &mut finder);

        finder.finish(workflow.unwrap_or(empty))
    }

    /// What `root` holds, or `None` when a key that the rest needs is wrong.
    fn read(mut root: Table<'_>, finder: &mut Finder<'_>) -> Option<Self> {
        let first = root.required("first", finder);
        let first = first.and_then(|entry| Some((entry.at, entry.string(finder)?)));

        let lets = root.take("let").and_then(|entry| entry.table(finder));
        let lets = lets.map(|table| read_lets(table, finder));
        let mut checker = Checker::new(lets.unwrap_or_default());

        checker.check_lets(finder);

        let states = root.required("state", finder);
        let states = states.and_then(|entry| entry.table(finder));

        root.refuse_rest(finder);

        let mut reader = StateReader {
            checker: &mut checker,
            ids: BTreeSet::new(),
            targets: Vec::new(),
        };
        let states: BTreeMap<String, State> = states?
            .into_entries()
            .map(|entry| (entry.name.clone(), reader.state(entry, finder)))
            .collect();

        for (at, state) in reader.targets.iter().chain(&first) {
            if !states.contains_key(state) {
                finder.add(*at, format!("the state {state:?} does not exist"));
            }
        }

        Some(Self {
            first: first?.1,
            lets: checker.into_lets(),
            states,
        })
    }
}

/// The expressions of `[let]`, each with its place in the file. One that does not compile is there without its
/// expression: its name exists.
fn read_lets(table: Table<'_>, finder: &mut Finder<'_>) -> expression::Lets {
    let mut lets = BTreeMap::new();

    for entry in table.into_entries() {
        let (name, at) = (entry.name.clone(), entry.at);

        if let Some(problem) = expression::refused_name(&name) {
            finder.add(at, format!("the let {name:?} {problem}"));
        }

        lets.insert(name, (at, read_expression(entry, finder)));
    }

    lets
}

fn read_expression(entry: Entry<'_>, finder: &mut Finder<'_>) -> Option<Expression> {
    let at = entry.at;
    let source = entry.string(finder)?;

    Expression::compile(source)
        .map_err(|problems| {
            for problem in problems {
                finder.add(at, format!("not a CEL expression: {problem}"));
            }
        })
        .ok()
}

/// Reads the states, and keeps what is checked across them.
struct StateReader<'a> {
    checker: &'a mut Checker,
    /// The ids of the transitions read so far.
    ids: BTreeSet<String>,
    /// The states that the transitions go to.
    targets: Vec<Target>,
}

impl StateReader<'_> {
    fn state(&mut self, entry: Entry<'_>, finder: &mut Finder<'_>) -> State {
        let (at, path) = (entry.at, entry.path.clone());
        let Some(mut table) = entry.table(finder) else {
            return State::default();
        };

        let task = table.take("do");
        let next = table.take("next");

        table.refuse_rest(finder);

        if task.is_some() != next.is_some() {
            let problem = "must have both `do` and `next`, or none of them to end the run";

            finder.add(at, format!("{path} {problem}"));
        }

        State {
            task: task.and_then(|entry| entry.string(finder)),
            next: next.map_or_else(Vec::new, |entry| self.transitions(entry, finder)),
        }
    }

    fn transitions(&mut self, entry: Entry<'_>, finder: &mut Finder<'_>) -> Vec<Transition> {
        let (at, path) = (entry.at, entry.path.clone());
        let Some(lines) = entry.list(finder) else {
            return Vec::new();
        };
        let count = lines.len();

        if count == 0 {
            finder.add(at, format!("{path} must not be empty"));
        }

        lines
            .into_iter()
            .enumerate()
            .filter_map(|(i, line)| self.transition(line, i + 1 == count, finder))
            .collect()
    }

    fn transition(
        &mut self,
        entry: Entry<'_>,
        is_last: bool,
        finder: &mut Finder<'_>,
    ) -> Option<Transition> {
        let at = entry.at;
        let mut table = entry.table(finder)?;
        let id = table.required("id", finder);
        let guard = table.take("if");
        let to = table.required("to", finder);

        table.refuse_rest(finder);

        match (&guard, is_last) {
            (Some(guard), true) => {
                finder.add(guard.at, "the last line of `next` must have no `if`");
            }
            (None, false) => {
                finder.add(at, "a line with no `if` must be the last one of `next`");
            }
            _ => {}
        }

        let id = id.and_then(|entry| entry.string(finder));
        let guard = guard.and_then(|entry| self.guard(entry, finder));
        let to = to.and_then(|entry| Some((entry.at, entry.string(finder)?)));

        if let Some(id) = &id
            && !self.ids.insert(id.clone())
        {
            finder.add(at, format!("the id {id:?} is already taken"));
        }

        self.targets.extend(to.clone());

        Some(Transition {
            id: id?,
            guard,
            to: to?.1,
        })
    }

    fn guard(&mut self, entry: Entry<'_>, finder: &mut Finder<'_>) -> Option<Expression> {
        let at = entry.at;
        let guard = read_expression(entry, finder)?;

        self.checker.check_guard(at, &guard, finder);
        Some(guard)
    }
}
