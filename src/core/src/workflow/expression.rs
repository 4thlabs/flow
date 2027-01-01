//! The CEL expressions of a workflow, and the check of the names and the keys they read.

use std::collections::{BTreeMap, BTreeSet};

use cel::common::ast::{CallExpr, ComprehensionExpr, EntryExpr, Expr, LiteralValue, operators};
use cel::{Env, IdedExpr, Program};
use flow_api::Form;

use super::Workflow;
use super::points::Points;
use crate::journal::MAINTAINER;
use crate::problems::Finder;

/// The names that flow gives to an expression. A `let` cannot take one. `run` is for the prompts only, `point` for the
/// rules of a kind of point only.
pub(super) const REPORT: &str = "report";
pub(super) const PREVIOUS: &str = "previous";
pub(super) const LAST: &str = "last";
pub(super) const ALL: &str = "all";
pub(super) const RUN: &str = "run";
pub(super) const POINT: &str = "point";

/// The function that gives the points of some kinds of a report or of a list of reports, as `report.points('finding')`,
/// and all of them with no kind.
pub(super) const POINTS_OF: &str = "points";

/// The function that gives those of a list of reports or of messages that came after one, as
/// `all.check.since(last.write)`.
pub(super) const SINCE: &str = "since";

/// The function that gives the one of some reports or messages that came last, as `latest(last.check, last.write)`.
pub(super) const LATEST: &str = "latest";

/// A CEL expression that compiles.
#[derive(Debug)]
pub struct Expression {
    source: String,
    program: Program,
}

impl Expression {
    /// Compiles `source`, which is at the byte `at` of the file, or `None` when it is wrong.
    pub(super) fn compile_at(at: usize, source: String, finder: &mut Finder<'_>) -> Option<Self> {
        match Program::compile(&source) {
            Ok(program) => Some(Self { source, program }),
            Err(errors) => {
                for error in errors.errors {
                    let problem = error.msg.replace('\n', " ");

                    finder.add(at, format!("not a CEL expression: {problem}"));
                }

                None
            }
        }
    }

    /// What evaluates it.
    pub(super) fn program(&self) -> &Program {
        &self.program
    }

    /// The expression, as the workflow writes it.
    pub fn source(&self) -> &str {
        &self.source
    }
}

/// Why a `let` cannot be called `name`, or `None` when it can.
pub(super) fn refused_name(name: &str) -> Option<&'static str> {
    if [REPORT, PREVIOUS, LAST, ALL, RUN, POINT].contains(&name) {
        return Some("has a name that flow gives");
    }

    if Env::stdlib().types().find_type(name).is_some() {
        return Some("has the name of a type of CEL");
    }

    match Program::compile(name) {
        // `.x` is the name `x`, written another way.
        Ok(program)
            if !name.starts_with('.')
                && program.expression().expr == Expr::Ident(name.to_owned()) =>
        {
            None
        }
        _ => Some("is not a name in CEL"),
    }
}

/// What an expression gives, as far as it tells which keys can be read from it.
#[derive(Debug, Clone, PartialEq)]
enum Shape {
    /// Anything: no key read from it is checked.
    Any,
    /// The element of an empty list: there is none.
    Nothing,
    /// A text or a number, never true or false.
    Value,
    List(Box<Shape>),
    /// A map that the expression builds, whose keys are not checked.
    Map,
    /// An object of the journal.
    Object(Object),
}

/// The objects of the memory of a run.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Object {
    /// A report, with the `n` of its entry.
    Report,
    /// A message of the maintainer.
    Message,
    /// A report or a message, as `latest` gives of one of each: only their `n` can be read.
    Entry,
    /// A point of a report.
    Point,
    /// `last`: the last report of each task, and the last message of the maintainer.
    Last,
    /// `all`: the reports of each task, and the messages of the maintainer.
    All,
    /// `run`, what only flow knows.
    Run,
}

/// What each key of a point holds, by its name: those that the kinds of the workflow declare, and `kind`.
type PointKeys = BTreeMap<String, Shape>;

/// What the checker knows of a workflow.
#[derive(Debug)]
struct Known {
    /// What the keys of a point hold.
    points: PointKeys,
    /// The kinds of points.
    kinds: BTreeSet<String>,
    /// The tasks.
    tasks: BTreeSet<String>,
}

/// The keys of the points of `points`. A key of two forms, in two kinds, can be anything.
fn point_keys(points: &Points) -> PointKeys {
    let mut keys = PointKeys::from([("kind".to_owned(), Shape::Value)]);
    let declared = points.kinds().values().flat_map(|kind| &kind.keys);

    for (name, key) in declared {
        let shape = match key.form {
            Form::Texts | Form::Refs(_) => Shape::List(Box::new(Shape::Value)),
            Form::Text | Form::Id | Form::Ref(_) | Form::OneOf(_) => Shape::Value,
        };
        let shape = match keys.remove(name) {
            Some(known) if known != shape => Shape::Any,
            _ => shape,
        };

        keys.insert(name.clone(), shape);
    }

    keys
}

impl Object {
    /// What `key` holds, or `None` when the object has no such key.
    fn key(self, key: &str, known: &Known) -> Option<Shape> {
        let is_task = known.tasks.contains(key);

        match (self, key) {
            (Self::Message, "n" | "from" | "to" | "answers" | "state" | "words") => {
                Some(Shape::Value)
            }
            (Self::Entry, "n") => Some(Shape::Value),
            (Self::Report, "points") => Some(Shape::list(Self::Point)),
            (Self::Report, "n" | "task" | "outcome" | "head" | "summary") => Some(Shape::Value),
            (Self::Point, key) => known.points.get(key).cloned(),
            (Self::Last, MAINTAINER) => Some(Shape::Object(Self::Message)),
            (Self::All, MAINTAINER) => Some(Shape::list(Self::Message)),
            (Self::Last, _) if is_task => Some(Shape::Object(Self::Report)),
            (Self::All, _) if is_task => Some(Shape::list(Self::Report)),
            (
                Self::Run,
                "repo" | "subject" | "brief" | "worktree" | "branch" | "head" | "scratch"
                | "language" | "stateless",
            ) => Some(Shape::Value),
            (Self::Run, "earlier") => Some(Shape::List(Box::new(Shape::Value))),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Report => "a report",
            Self::Message => "a message of the maintainer",
            Self::Entry => "a report or a message",
            Self::Point => "a point",
            Self::Last => "`last`, by task,",
            Self::All => "`all`, by task,",
            Self::Run => "run",
        }
    }
}

impl Shape {
    fn list(of: Object) -> Self {
        Self::List(Box::new(Self::Object(of)))
    }

    /// The shape of what is either `self` or `other`.
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Nothing, shape) | (shape, Self::Nothing) => shape,
            (Self::List(one), Self::List(other)) => Self::List(Box::new(one.or(*other))),
            (one, other) if one == other => one,
            // A report and a message share their `n`, and nothing else.
            (one, other) if one.is_known_entry() && other.is_known_entry() => {
                Self::Object(Object::Entry)
            }
            _ => Self::Any,
        }
    }

    /// Whether it is a report or a message, which have an `n`.
    fn is_known_entry(&self) -> bool {
        matches!(
            self,
            Self::Object(Object::Report | Object::Message | Object::Entry)
        )
    }

    /// Whether it can be a report or a message: what `since` and `latest` read.
    fn is_entry(&self) -> bool {
        self.is_known_entry() || *self == Self::Any
    }

    /// Whether it can be a list of reports or of messages.
    fn is_entries(&self) -> bool {
        match self {
            Self::List(element) => element.is_entry() || **element == Self::Nothing,
            shape => *shape == Self::Any,
        }
    }

    /// Whether it can be a report, or a list of reports.
    fn has_points(&self) -> bool {
        let is_report = |shape: &Self| matches!(shape, Self::Object(Object::Report) | Self::Any);

        match self {
            Self::List(element) => is_report(element) || **element == Self::Nothing,
            shape => is_report(shape),
        }
    }

    /// The shape of an element of `self`.
    fn element(self) -> Self {
        match self {
            Self::List(element) => *element,
            _ => Self::Any,
        }
    }
}

/// The expressions of `[let]` by name, each with its place in the file, and `None` for one that does not compile.
pub(super) type Lets<'a> = BTreeMap<&'a str, (usize, Option<&'a Expression>)>;

/// Checks the names and the keys that the expressions of a workflow read.
pub(super) struct Checker<'a> {
    /// The functions and the types of CEL.
    cel: Env,
    lets: Lets<'a>,
    /// What each `let` gives, once it is checked, or `None` while it is.
    shapes: BTreeMap<&'a str, Option<Shape>>,
    /// Whether `run` can be read.
    is_prompt: bool,
    known: Known,
}

impl<'a> Checker<'a> {
    /// For the expressions of a workflow whose kinds of points are `points` and whose tasks are `tasks`.
    pub(super) fn new<'t>(
        lets: Lets<'a>,
        points: &Points,
        tasks: impl IntoIterator<Item = &'t String>,
    ) -> Self {
        let known = Known {
            points: point_keys(points),
            kinds: points.kinds().keys().cloned().collect(),
            tasks: tasks.into_iter().cloned().collect(),
        };

        Self {
            cel: Env::stdlib(),
            lets,
            shapes: BTreeMap::new(),
            is_prompt: false,
            known,
        }
    }

    /// For the expressions of a prompt of `workflow`, whose `let` are checked already.
    pub(super) fn for_prompt(workflow: &'a Workflow) -> Self {
        let lets = workflow
            .lets
            .iter()
            .map(|(name, expression)| (name.as_str(), (0, Some(expression))));

        Self {
            is_prompt: true,
            ..Self::new(lets.collect(), &workflow.points, workflow.tasks.keys())
        }
    }

    /// Checks every `let`, even one that nothing uses.
    pub(super) fn check_lets(&mut self, finder: &mut Finder<'_>) {
        let names: Vec<&str> = self.lets.keys().copied().collect();

        for name in names {
            self.shape_of_let(name, 0, finder);
        }
    }

    /// Checks `guard`, which is at the byte `at` of the file.
    pub(super) fn check_guard(&mut self, at: usize, guard: &Expression, finder: &mut Finder<'_>) {
        let shape = Walk::new(self, at, finder).shape_of(guard.program.expression());

        if !matches!(shape, Shape::Any | Shape::Nothing) {
            finder.add(at, "a guard must give true or false");
        }
    }

    /// Checks `rule`, a rule of a kind of point, which is at the byte `at` of the file: it reads `point`.
    pub(super) fn check_rule(&mut self, at: usize, rule: &Expression, finder: &mut Finder<'_>) {
        let mut walk = Walk::new(self, at, finder);

        walk.scope
            .push((POINT.to_owned(), Shape::Object(Object::Point)));

        let shape = walk.shape_of(rule.program.expression());

        if !matches!(shape, Shape::Any | Shape::Nothing) {
            finder.add(at, "a rule of a point must give true or false");
        }
    }

    /// Checks `expression`, which is at the byte `at` of a prompt.
    pub(super) fn check_value(&mut self, at: usize, value: &Expression, finder: &mut Finder<'_>) {
        Walk::new(self, at, finder).shape_of(value.program.expression());
    }

    /// What the `let` called `name` gives, or `None` when there is no such `let`. Checks it the first time: in a prompt,
    /// whose `let` are in another file, at `used`, where the prompt uses it.
    fn shape_of_let(&mut self, name: &str, used: usize, finder: &mut Finder<'_>) -> Option<Shape> {
        let (&name, &(at, expression)) = self.lets.get_key_value(name)?;
        let at = if self.is_prompt { used } else { at };

        match self.shapes.get(name) {
            Some(Some(shape)) => return Some(shape.clone()),
            Some(None) => {
                finder.add(at, format!("the let {name:?} uses itself"));
                return Some(Shape::Any);
            }
            None => {}
        }

        self.shapes.insert(name, None);

        let shape = expression.map_or(Shape::Any, |expression| {
            Walk::new(self, at, finder).shape_of(expression.program.expression())
        });

        self.shapes.insert(name, Some(shape.clone()));
        Some(shape)
    }
}

/// The walk of one expression.
struct Walk<'a, 'l, 'f> {
    checker: &'a mut Checker<'l>,
    /// Where the expression is in the file.
    at: usize,
    finder: &'a mut Finder<'f>,
    /// The variables of the loops around, such as `p` in `points.filter(p, ...)`, the nearest last.
    scope: Vec<(String, Shape)>,
}

impl<'a, 'l, 'f> Walk<'a, 'l, 'f> {
    fn new(checker: &'a mut Checker<'l>, at: usize, finder: &'a mut Finder<'f>) -> Self {
        let scope = Vec::new();

        Self {
            checker,
            at,
            finder,
            scope,
        }
    }

    /// What `expression` gives. Each part of it is walked once, so that each problem is found.
    fn shape_of(&mut self, expression: &IdedExpr) -> Shape {
        match &expression.expr {
            Expr::Unspecified | Expr::Literal(LiteralValue::Boolean(_)) => Shape::Any,
            Expr::Literal(_) => Shape::Value,
            Expr::Ident(name) => self.name(name),
            Expr::Select(select) => {
                let shape = self.shape_of(&select.operand);
                let value = self.key(shape, &select.field);

                // `has(report.head)` gives true or false, not the value.
                if select.test { Shape::Any } else { value }
            }
            Expr::Call(call) => self.call(call),
            Expr::List(list) => {
                let elements = list.elements.iter();
                let element = elements.fold(Shape::Nothing, |shape, element| {
                    shape.or(self.shape_of(element))
                });

                Shape::List(Box::new(element))
            }
            Expr::Map(map) => self.entries(map.entries.iter().map(|entry| &entry.expr)),
            Expr::Struct(object) => {
                self.add(format!(
                    "{:?} is not a type that flow gives",
                    object.type_name
                ));
                self.entries(object.entries.iter().map(|entry| &entry.expr))
            }
            Expr::Comprehension(comprehension) => self.comprehension(comprehension),
        }
    }

    fn name(&mut self, name: &str) -> Shape {
        let in_scope = self.scope.iter().rev().find(|(known, _)| known == name);

        if let Some((_, shape)) = in_scope {
            return shape.clone();
        }

        // `.x` is `x` outside of the loops.
        let name = name.strip_prefix('.').unwrap_or(name);

        match name {
            // The report of the task of a prompt has not come.
            REPORT if self.checker.is_prompt => {
                self.add(format!(
                    "{REPORT:?} is for the guards and the rules: a prompt reads {PREVIOUS:?}, the report before its task"
                ));
                return Shape::Object(Object::Report);
            }
            REPORT | PREVIOUS => return Shape::Object(Object::Report),
            LAST => return Shape::Object(Object::Last),
            ALL => return Shape::Object(Object::All),
            RUN if self.checker.is_prompt => return Shape::Object(Object::Run),
            RUN => {
                self.add(format!("{RUN:?} is for the prompts only"));
                return Shape::Any;
            }
            // A type, as in `type(report.head) == null_type`.
            _ if self.checker.cel.types().find_type(name).is_some() => return Shape::Any,
            _ => {}
        }

        self.checker
            .shape_of_let(name, self.at, self.finder)
            .unwrap_or_else(|| {
                self.add(format!("{name:?} is not a let, nor a name that flow gives"));
                Shape::Any
            })
    }

    /// What `key` holds in a value of the shape `of`.
    fn key(&mut self, of: Shape, key: &str) -> Shape {
        match of {
            Shape::Object(object) => object.key(key, &self.checker.known).unwrap_or_else(|| {
                self.add(format!("{} has no key {key:?}", object.name()));
                Shape::Any
            }),
            // CEL selects no key in a list: the points of a list of reports are a call.
            Shape::List(_) if key == "points" && of.has_points() => {
                self.add(format!(
                    "a list has no key {key:?}: the points of a list of reports are `xs.points()`"
                ));
                Shape::list(Object::Point)
            }
            Shape::List(_) => {
                self.add(format!("a list has no key {key:?}"));
                Shape::Any
            }
            Shape::Value => {
                self.add(format!("a text or a number has no key {key:?}"));
                Shape::Any
            }
            Shape::Any | Shape::Nothing | Shape::Map => Shape::Any,
        }
    }

    /// What a function or an operator gives.
    fn call(&mut self, call: &CallExpr) -> Shape {
        let target = call.target.as_deref();
        let values: Vec<Shape> = target
            .into_iter()
            .chain(&call.args)
            .map(|value| self.shape_of(value))
            .collect();

        match call.func_name.as_str() {
            POINTS_OF => return self.points_of(call, &values),
            SINCE => return self.since(call, &values),
            LATEST => return self.latest(call, &values),
            _ => {}
        }

        self.check_function(call);

        match (call.func_name.as_str(), values.as_slice()) {
            (operators::CONDITIONAL, [_, yes, no]) => yes.clone().or(no.clone()),
            (operators::ADD, [left, right]) => left.clone().or(right.clone()),
            (operators::INDEX, [of, _]) => match call.args.last().map(|index| &index.expr) {
                // `report["head"]` is `report.head`.
                Some(Expr::Literal(LiteralValue::String(key))) => self.key(of.clone(), key.inner()),
                _ => of.clone().element(),
            },
            (
                "size"
                | operators::SUBSTRACT
                | operators::MULTIPLY
                | operators::DIVIDE
                | operators::MODULO
                | operators::NEGATE,
                _,
            ) => Shape::Value,
            _ => Shape::Any,
        }
    }

    /// What `r.points('a', 'b')` gives: the points of kinds that the workflow declares, of a report or of each report
    /// of a list, and with no kind all their points.
    fn points_of(&mut self, call: &CallExpr, values: &[Shape]) -> Shape {
        let points = Shape::list(Object::Point);

        if call.target.is_none() {
            self.add(format!(
                "{POINTS_OF:?} is written `report.points('kind', ...)`"
            ));
            return points;
        }

        if !values[0].has_points() {
            self.add(format!(
                "{POINTS_OF:?} gives the points of a report, or of a list of reports"
            ));
        }

        for kind in &call.args {
            match &kind.expr {
                Expr::Literal(LiteralValue::String(kind))
                    if !self.checker.known.kinds.contains(kind.inner()) =>
                {
                    self.add(format!("no kind of point {:?}", kind.inner()));
                }
                Expr::Literal(LiteralValue::String(_)) => {}
                _ => self.add(format!("{POINTS_OF:?} takes the names of kinds, as texts")),
            }
        }

        points
    }

    /// What `xs.since(r)` gives: those of `xs`, a list of reports or of messages, that came after `r`.
    fn since(&mut self, call: &CallExpr, values: &[Shape]) -> Shape {
        let (Some(_), [entries, after]) = (&call.target, values) else {
            self.add(format!("{SINCE:?} is written `all.task.since(report)`"));
            return Shape::Any;
        };

        if !entries.is_entries() {
            self.add(format!("{SINCE:?} reads a list of reports or of messages"));
            return Shape::Any;
        }

        if !after.is_entry() {
            self.add(format!("{SINCE:?} takes a report or a message"));
        }

        entries.clone()
    }

    /// What `latest(a, b)` gives: the one of these reports or messages, or of those of these lists, that came last.
    fn latest(&mut self, call: &CallExpr, values: &[Shape]) -> Shape {
        if call.target.is_some() || values.is_empty() {
            self.add(format!("{LATEST:?} is written `latest(report, report)`"));
            return Shape::Any;
        }

        if !values
            .iter()
            .all(|value| value.is_entry() || value.is_entries())
        {
            self.add(format!(
                "{LATEST:?} takes reports or messages, or lists of them"
            ));
            return Shape::Any;
        }

        let entries = values.iter().cloned().map(|value| match value {
            Shape::List(element) => *element,
            value => value,
        });

        match entries.reduce(Shape::or) {
            // Lists that are always empty, as `[]`: the latest is an empty entry.
            Some(Shape::Nothing) => Shape::Object(Object::Entry),
            shape => shape.unwrap_or(Shape::Any),
        }
    }

    /// Refuses a function that CEL does not have, or not with these arguments.
    fn check_function(&mut self, call: &CallExpr) {
        let name = call.func_name.trim_start_matches('.');

        // An operator, such as `_+_`, is not written as a name.
        if !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return;
        }

        let is_method = call.target.is_some();
        let count = call.args.len() + usize::from(is_method);

        let problem = match self.checker.cel.function(name) {
            None => "is not a function that flow gives",
            Some(function)
                if !function.overloads().any(|overload| {
                    overload.is_member_function() == is_method
                        && overload.arg_types().len() == count
                }) =>
            {
                "does not take these arguments"
            }
            Some(_) => return,
        };

        self.add(format!("{name:?} {problem}"));
    }

    fn entries<'e>(&mut self, entries: impl Iterator<Item = &'e EntryExpr>) -> Shape {
        for entry in entries {
            match entry {
                EntryExpr::StructField(field) => {
                    self.shape_of(&field.value);
                }
                EntryExpr::MapEntry(entry) => {
                    self.shape_of(&entry.key);
                    self.shape_of(&entry.value);
                }
            }
        }

        Shape::Map
    }

    /// What a loop gives: `filter`, `map`, `exists` and the others are all written as one, which adds each element to
    /// an accumulator.
    fn comprehension(&mut self, comprehension: &ComprehensionExpr) -> Shape {
        let outer = self.scope.len();
        let element = self.shape_of(&comprehension.iter_range).element();
        let start = self.shape_of(&comprehension.accu_init);
        let accumulator = &comprehension.accu_var;

        self.scope.push((accumulator.clone(), start.clone()));
        self.scope.push((comprehension.iter_var.clone(), element));

        if let Some(second) = &comprehension.iter_var2 {
            self.scope.push((second.clone(), Shape::Any));
        }

        self.shape_of(&comprehension.loop_cond);

        let step = self.shape_of(&comprehension.loop_step);

        self.scope.truncate(outer);
        self.scope.push((accumulator.clone(), start.or(step)));

        let result = self.shape_of(&comprehension.result);

        self.scope.truncate(outer);
        result
    }

    fn add(&mut self, problem: String) {
        self.finder.add(self.at, problem);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Known, Object, Shape, point_keys};
    use crate::journal::{Entry, What};
    use crate::workflow::Workflow;

    /// Refuses a key of `value` that a guard could not read.
    fn check_keys(object: Object, value: &Value, known: &Known) {
        for (key, value) in value.as_object().expect("an object") {
            match (object.key(key, known), value) {
                (Some(Shape::Object(object)), value) => check_keys(object, value, known),
                (Some(Shape::List(element)), Value::Array(values)) => {
                    if let Shape::Object(object) = *element {
                        values
                            .iter()
                            .for_each(|value| check_keys(object, value, known));
                    }
                }
                (Some(_), _) => {}
                (None, _) => panic!("a guard cannot read {key:?} of {}", object.name()),
            }
        }
    }

    /// The form of a report and of a message is written twice: in their types, and in `Object::key`. A point has the
    /// keys of its kind.
    #[test]
    fn a_guard_can_read_every_key_of_the_memory() {
        let workflow = r#"description = "d"
first = "A"
agents = {}
tasks = {}
state.A = {}
points.finding = { about = "a", keys = { text = "text: t", severity = "high | low: s" } }
"#;
        let workflow = Workflow::parse(workflow).expect("a workflow");
        let known = Known {
            points: point_keys(&workflow.points),
            kinds: workflow.points.kinds().keys().cloned().collect(),
            tasks: ["t".to_owned()].into(),
        };
        let points = r#"[
            {"kind": "question", "text": "x", "options": ["a"], "detail": "d"},
            {"kind": "finding", "text": "x", "severity": "high"}
        ]"#;
        let report = format!(
            r#"{{"task": "t", "outcome": "done", "head": "abc", "summary": "s", "points": {points}}}"#
        );
        let report: Value = serde_json::from_str(&report).expect("a report");
        let mut numbered = report.clone();

        numbered["n"] = json!(1);
        check_keys(Object::Report, &numbered, &known);
        check_keys(
            Object::Last,
            &json!({ "t": numbered, "maintainer": {} }),
            &known,
        );

        let words = || "x".to_owned();

        for what in [
            What::Message {
                to: words(),
                words: words(),
            },
            What::Answer {
                answers: words(),
                words: words(),
            },
            What::Restart {
                state: words(),
                words: words(),
            },
        ] {
            let entry = Entry {
                n: 1,
                from: words(),
                at: None,
                what,
            };
            let entry = serde_json::to_value(entry).expect("JSON");

            check_keys(Object::Message, &entry, &known);
        }
    }
}
