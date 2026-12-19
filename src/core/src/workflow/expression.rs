//! The CEL expressions of a workflow, and the check of the names and the keys they read.

use std::collections::BTreeMap;

use cel::common::ast::{CallExpr, ComprehensionExpr, EntryExpr, Expr, LiteralValue, operators};
use cel::{Env, IdedExpr, Program};

use super::points::{Form, Points};
use crate::problems::Finder;

/// The names that flow gives to an expression. A `let` cannot take one. `run` is for the prompts only.
pub(super) const JOURNAL: &str = "journal";
pub(super) const REPORTS: &str = "reports";
pub(super) const REPORT: &str = "report";
pub(super) const RUN: &str = "run";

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
    if [JOURNAL, REPORTS, REPORT, RUN].contains(&name) {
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

/// The objects of the journal.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Object {
    /// An entry of `journal`.
    Entry,
    /// The report of an entry of `journal`, as the agent gave it.
    Given,
    /// An element of `reports`: a report, with the `n` of its entry.
    Report,
    /// A point of a report.
    Point,
    /// `run`, what only flow knows.
    Run,
}

/// What each key of a point holds, by its name: those that the kinds of the workflow declare, and `kind`.
type PointKeys = BTreeMap<String, Shape>;

/// The keys of the points of `points`. A key of two forms, in two kinds, can be anything.
fn point_keys(points: &Points) -> PointKeys {
    let mut keys = PointKeys::from([("kind".to_owned(), Shape::Value)]);
    let declared = points.kinds().values().flat_map(|kind| &kind.keys);

    for (name, key) in declared {
        let shape = match key.form {
            Form::Texts => Shape::List(Box::new(Shape::Value)),
            Form::Text | Form::OneOf(_) => Shape::Value,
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
    /// What `key` holds, or `None` when the object has no such key. A point has the keys `points`.
    fn key(self, key: &str, points: &PointKeys) -> Option<Shape> {
        match (self, key) {
            (Self::Entry, "report") => Some(Shape::Object(Self::Given)),
            (Self::Entry, "n" | "from" | "to" | "answers" | "state" | "words") => {
                Some(Shape::Value)
            }
            (Self::Report, "n") => Some(Shape::Value),
            (Self::Given | Self::Report, "points") => Some(Shape::list(Self::Point)),
            (Self::Given | Self::Report, "task" | "outcome" | "head" | "summary") => {
                Some(Shape::Value)
            }
            (Self::Point, key) => points.get(key).cloned(),
            (
                Self::Run,
                "repo" | "subject" | "worktree" | "branch" | "head" | "scratch" | "language",
            ) => Some(Shape::Value),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Entry => "an entry of the journal",
            Self::Given | Self::Report => "a report",
            Self::Point => "a point",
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
            _ => Self::Any,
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
    /// What the keys of a point hold.
    points: PointKeys,
}

impl<'a> Checker<'a> {
    /// For the expressions of a workflow.
    pub(super) fn new(lets: Lets<'a>, points: &Points) -> Self {
        Self {
            cel: Env::stdlib(),
            lets,
            shapes: BTreeMap::new(),
            is_prompt: false,
            points: point_keys(points),
        }
    }

    /// For the expressions of a prompt, with the `let` of its workflow, which are checked already.
    pub(super) fn for_prompt(lets: &'a BTreeMap<String, Expression>, points: &Points) -> Self {
        let lets = lets
            .iter()
            .map(|(name, expression)| (name.as_str(), (0, Some(expression))));

        Self {
            is_prompt: true,
            ..Self::new(lets.collect(), points)
        }
    }

    /// Checks every `let`, even one that nothing uses.
    pub(super) fn check_lets(&mut self, finder: &mut Finder<'_>) {
        let names: Vec<&str> = self.lets.keys().copied().collect();

        for name in names {
            self.shape_of_let(name, finder);
        }
    }

    /// Checks `guard`, which is at the byte `at` of the file.
    pub(super) fn check_guard(&mut self, at: usize, guard: &Expression, finder: &mut Finder<'_>) {
        let shape = Walk::new(self, at, finder).shape_of(guard.program.expression());

        if !matches!(shape, Shape::Any | Shape::Nothing) {
            finder.add(at, "a guard must give true or false");
        }
    }

    /// Checks `check`, which is at the byte `at` of the file.
    pub(super) fn check_check(&mut self, at: usize, check: &Expression, finder: &mut Finder<'_>) {
        let expression = check.program.expression();
        let shape = Walk::new(self, at, finder).shape_of(expression);
        let is_texts = match &shape {
            Shape::Any | Shape::Nothing => !self.gives_true_or_false(&expression.expr, 0),
            Shape::List(element) => {
                matches!(**element, Shape::Any | Shape::Nothing | Shape::Value)
                    && !self.gives_list_of_true_or_false(&expression.expr)
            }
            _ => false,
        };

        if !is_texts {
            finder.add(
                at,
                "a check must give a list of texts, the problems that it finds",
            );
        }
    }

    /// Whether `expression` gives true or false, as a guard: what is known of it from its last step, through the `let`
    /// that it names. `depth` stops at a `let` that uses itself, which is told already.
    fn gives_true_or_false(&self, expression: &Expr, depth: usize) -> bool {
        const BOOLEAN: [&str; 14] = [
            operators::LOGICAL_AND,
            operators::LOGICAL_OR,
            operators::LOGICAL_NOT,
            operators::EQUALS,
            operators::NOT_EQUALS,
            operators::LESS,
            operators::LESS_EQUALS,
            operators::GREATER,
            operators::GREATER_EQUALS,
            operators::IN,
            "contains",
            "startsWith",
            "endsWith",
            "matches",
        ];

        if depth > self.lets.len() {
            return false;
        }

        match expression {
            Expr::Literal(LiteralValue::Boolean(_)) => true,
            // `has(p.root)`.
            Expr::Select(select) => select.test,
            Expr::Call(call) if call.func_name == operators::CONDITIONAL => call.args[1..]
                .iter()
                .any(|branch| self.gives_true_or_false(&branch.expr, depth)),
            Expr::Call(call) => BOOLEAN.contains(&call.func_name.as_str()),
            // `exists` and `all` give what starts as true or false, `exists_one` a comparison.
            Expr::Comprehension(comprehension) => match &comprehension.result.expr {
                Expr::Ident(name) if *name == comprehension.accu_var => matches!(
                    comprehension.accu_init.expr,
                    Expr::Literal(LiteralValue::Boolean(_))
                ),
                result => self.gives_true_or_false(result, depth),
            },
            Expr::Ident(name) => {
                let name = name.strip_prefix('.').unwrap_or(name);
                let named = self.lets.get(name).and_then(|(_, expression)| *expression);

                named.is_some_and(|named| {
                    self.gives_true_or_false(&named.program.expression().expr, depth + 1)
                })
            }
            _ => false,
        }
    }

    /// Whether `expression` is a `map` whose elements are true or false, as `report.points.map(p, has(p.root))`.
    fn gives_list_of_true_or_false(&self, expression: &Expr) -> bool {
        let Expr::Comprehension(comprehension) = expression else {
            return false;
        };
        // `map` adds `[element]` to its list at each step, when the element is kept.
        let step = match &comprehension.loop_step.expr {
            Expr::Call(call) if call.func_name == operators::CONDITIONAL => &call.args[1].expr,
            step => step,
        };
        let Expr::Call(add) = step else {
            return false;
        };
        let Some(Expr::List(added)) = add.args.last().map(|added| &added.expr) else {
            return false;
        };

        add.func_name == operators::ADD
            && added
                .elements
                .iter()
                .any(|element| self.gives_true_or_false(&element.expr, 0))
    }

    /// Checks `expression`, which is at the byte `at` of a prompt.
    pub(super) fn check_value(&mut self, at: usize, value: &Expression, finder: &mut Finder<'_>) {
        Walk::new(self, at, finder).shape_of(value.program.expression());
    }

    /// What the `let` called `name` gives, or `None` when there is no such `let`. Checks it the first time.
    fn shape_of_let(&mut self, name: &str, finder: &mut Finder<'_>) -> Option<Shape> {
        let (&name, &(at, expression)) = self.lets.get_key_value(name)?;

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
            JOURNAL => return Shape::list(Object::Entry),
            REPORTS => return Shape::list(Object::Report),
            REPORT => return Shape::Object(Object::Report),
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
            .shape_of_let(name, self.finder)
            .unwrap_or_else(|| {
                self.add(format!("{name:?} is not a let, nor a name that flow gives"));
                Shape::Any
            })
    }

    /// What `key` holds in a value of the shape `of`.
    fn key(&mut self, of: Shape, key: &str) -> Shape {
        match of {
            Shape::Object(object) => object.key(key, &self.checker.points).unwrap_or_else(|| {
                self.add(format!("{} has no key {key:?}", object.name()));
                Shape::Any
            }),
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
    use serde_json::Value;

    use super::{Object, PointKeys, Shape, point_keys};
    use crate::journal::{Entry, What};
    use crate::workflow::Workflow;

    /// Refuses a key of `value` that a guard could not read.
    fn check_keys(object: Object, value: &Value, points: &PointKeys) {
        for (key, value) in value.as_object().expect("an object") {
            match (object.key(key, points), value) {
                (Some(Shape::Object(object)), value) => check_keys(object, value, points),
                (Some(Shape::List(element)), Value::Array(values)) => {
                    if let Shape::Object(object) = *element {
                        values
                            .iter()
                            .for_each(|value| check_keys(object, value, points));
                    }
                }
                (Some(_), _) => {}
                (None, _) => panic!("a guard cannot read {key:?} of {}", object.name()),
            }
        }
    }

    /// The form of the journal is written twice: in its types, and in `Object::key`. A point has the keys of its kind.
    #[test]
    fn a_guard_can_read_every_key_of_the_journal() {
        let workflow = r#"description = "d"
first = "A"
agents = {}
tasks = {}
state.A = {}
points.finding = { about = "a", keys = { text = "text: t", severity = "high | low: s" } }
"#;
        let workflow = Workflow::parse(workflow).expect("a workflow");
        let keys = point_keys(&workflow.points);
        let points = r#"[
            {"kind": "question", "text": "x", "options": ["a"], "detail": "d"},
            {"kind": "finding", "text": "x", "severity": "high"}
        ]"#;
        let report = format!(
            r#"{{"task": "t", "outcome": "done", "head": "abc", "summary": "s", "points": {points}}}"#
        );
        let report = serde_json::from_str(&report).expect("a report");
        let words = || "x".to_owned();

        for what in [
            What::Report { report },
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
                what,
            };
            let entry = serde_json::to_value(entry).expect("JSON");

            check_keys(Object::Entry, &entry, &keys);
        }
    }
}
