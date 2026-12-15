//! The CEL expressions of a workflow, and the check of the names and the keys they read.

use std::collections::BTreeMap;

use cel::common::ast::{ComprehensionExpr, EntryExpr, Expr, operators};
use cel::{Env, IdedExpr, Program};

use crate::problems::Finder;

/// The names that flow gives to an expression. A `let` cannot take one. `run` is for the prompts only.
const JOURNAL: &str = "journal";
const REPORTS: &str = "reports";
const REPORT: &str = "report";
const RUN: &str = "run";

/// A CEL expression that compiles.
#[derive(Debug)]
pub struct Expression {
    source: String,
    program: Program,
}

impl Expression {
    /// Compiles `source`, or says what is wrong in it.
    pub(super) fn compile(source: String) -> Result<Self, Vec<String>> {
        match Program::compile(&source) {
            Ok(program) => Ok(Self { source, program }),
            Err(errors) => {
                let problems = errors.errors.into_iter();

                Err(problems.map(|error| error.msg.replace('\n', " ")).collect())
            }
        }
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

    match Program::compile(name) {
        Ok(program) if program.expression().expr == Expr::Ident(name.to_owned()) => None,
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
    List(Box<Shape>),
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
}

impl Object {
    /// What `key` holds, or `None` when the object has no such key.
    fn key(self, key: &str) -> Option<Shape> {
        match (self, key) {
            (Self::Entry, "report") => Some(Shape::Object(Self::Given)),
            (Self::Entry, "n" | "from" | "to" | "answers" | "words") => Some(Shape::Any),
            (Self::Report, "n") => Some(Shape::Any),
            (Self::Given | Self::Report, "points") => Some(Shape::list(Self::Point)),
            (Self::Given | Self::Report, "task" | "outcome" | "head" | "summary") => {
                Some(Shape::Any)
            }
            (
                Self::Point,
                "kind" | "text" | "id" | "severity" | "where" | "detail" | "again" | "options",
            ) => Some(Shape::Any),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Entry => "an entry of the journal",
            Self::Given | Self::Report => "a report",
            Self::Point => "a point",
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
pub(super) type Lets = BTreeMap<String, (usize, Option<Expression>)>;

/// Checks the names and the keys that the expressions of a workflow read.
pub(super) struct Checker {
    /// The functions of CEL.
    functions: Env,
    lets: Lets,
    /// What each `let` gives, once it is checked, or `None` while it is.
    shapes: BTreeMap<String, Option<Shape>>,
}

impl Checker {
    pub(super) fn new(lets: Lets) -> Self {
        Self {
            functions: Env::stdlib(),
            lets,
            shapes: BTreeMap::new(),
        }
    }

    /// Checks every `let`, even one that nothing uses.
    pub(super) fn check_lets(&mut self, finder: &mut Finder<'_>) {
        let names: Vec<String> = self.lets.keys().cloned().collect();

        for name in names {
            self.shape_of_let(&name, finder);
        }
    }

    /// Checks `guard`, which is at the byte `at` of the file.
    pub(super) fn check_guard(&mut self, at: usize, guard: &Expression, finder: &mut Finder<'_>) {
        let shape = Walk::new(self, at, finder).shape_of(guard.program.expression());

        if matches!(shape, Shape::List(_) | Shape::Object(_)) {
            finder.add(at, "a guard must give true or false");
        }
    }

    pub(super) fn into_lets(self) -> BTreeMap<String, Expression> {
        let lets = self.lets.into_iter();

        lets.filter_map(|(name, (_, expression))| Some((name, expression?)))
            .collect()
    }

    /// What the `let` called `name` gives, or `None` when there is no such `let`. Checks it the first time.
    fn shape_of_let(&mut self, name: &str, finder: &mut Finder<'_>) -> Option<Shape> {
        let at = self.lets.get(name)?.0;

        match self.shapes.get(name) {
            Some(Some(shape)) => return Some(shape.clone()),
            Some(None) => {
                finder.add(at, format!("the let {name:?} uses itself"));
                return Some(Shape::Any);
            }
            None => {}
        }

        self.shapes.insert(name.to_owned(), None);

        // Out of the map while it is walked, as the walk may check the other ones.
        let expression = self.lets.get_mut(name)?.1.take();
        let shape = expression.as_ref().map_or(Shape::Any, |expression| {
            Walk::new(self, at, finder).shape_of(expression.program.expression())
        });

        self.lets.insert(name.to_owned(), (at, expression));
        self.shapes.insert(name.to_owned(), Some(shape.clone()));
        Some(shape)
    }
}

/// The walk of one expression.
struct Walk<'a, 'f> {
    checker: &'a mut Checker,
    /// Where the expression is in the file.
    at: usize,
    finder: &'a mut Finder<'f>,
    /// The variables of the loops around, such as `p` in `points.filter(p, ...)`, the nearest last.
    scope: Vec<(String, Shape)>,
}

impl<'a, 'f> Walk<'a, 'f> {
    fn new(checker: &'a mut Checker, at: usize, finder: &'a mut Finder<'f>) -> Self {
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
            Expr::Unspecified | Expr::Literal(_) => Shape::Any,
            Expr::Ident(name) => self.name(name),
            Expr::Select(select) => {
                let shape = self.shape_of(&select.operand);
                let value = self.key(shape, &select.field);

                // `has(report.head)` gives true or false, not the value.
                if select.test { Shape::Any } else { value }
            }
            Expr::Call(call) => {
                let target = call.target.as_deref();
                let values = target.into_iter().chain(&call.args);
                let shapes = values.map(|value| self.shape_of(value)).collect();

                self.call(&call.func_name, shapes)
            }
            Expr::List(list) => {
                let elements = list.elements.iter();
                let element = elements.fold(Shape::Nothing, |shape, element| {
                    shape.or(self.shape_of(element))
                });

                Shape::List(Box::new(element))
            }
            Expr::Map(map) => self.entries(map.entries.iter().map(|entry| &entry.expr)),
            Expr::Struct(object) => self.entries(object.entries.iter().map(|entry| &entry.expr)),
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
            Shape::Object(object) => object.key(key).unwrap_or_else(|| {
                self.add(format!("{} has no key {key:?}", object.name()));
                Shape::Any
            }),
            Shape::List(_) => {
                self.add(format!("a list has no key {key:?}"));
                Shape::Any
            }
            Shape::Any | Shape::Nothing => Shape::Any,
        }
    }

    /// What the function or the operator `name` gives for `values`, its target first when it has one.
    fn call(&mut self, name: &str, values: Vec<Shape>) -> Shape {
        // An operator, such as `_+_`, is not written as a name.
        let is_name = name
            .trim_start_matches('.')
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_');
        let is_known = || {
            let name = name.trim_start_matches('.');

            self.checker.functions.function(name).is_some()
        };

        if is_name && !is_known() {
            self.add(format!("{name:?} is not a function of CEL"));
        }

        let mut values = values.into_iter();

        match (name, values.next(), values.next(), values.next()) {
            (operators::CONDITIONAL, _, Some(yes), Some(no)) => yes.or(no),
            (operators::ADD, Some(left), Some(right), _) => left.or(right),
            (operators::INDEX, Some(list), ..) => list.element(),
            _ => Shape::Any,
        }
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

        Shape::Any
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
