//! The kinds of points that a workflow declares, and `question`, flow's own: what a report may tell, and what its agent
//! reads of them in its system prompt.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use flow_api::{Point, Report, Said};
use serde::Deserialize;
use toml::Spanned;

use crate::journal::{Entry, is_finished, reports};
use crate::problems::Finder;

/// The kind that an agent asks the maintainer or another task with: a workflow does not declare it.
pub const QUESTION: &str = "question";

/// The key of a `question` that names the task that answers it.
pub const TO: &str = "to";

/// The kinds of points of a workflow, by name, `question` with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Points(BTreeMap<String, Kind>);

/// A kind of point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kind {
    /// What it is, for the agent.
    pub about: String,
    /// Its keys, by name, with no `kind`.
    pub keys: BTreeMap<String, Key>,
    /// What begins the ids that flow gives to its points, such as `F` for `F8`, when it has a key of the form `id`.
    pub prefix: Option<String>,
}

/// An id that flow gave to a point of a report, which left it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
    /// The place of the point in its report, from 0.
    pub point: usize,
    /// The id.
    pub id: String,
}

/// A key of a kind of point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// What it holds.
    pub form: Form,
    /// Whether a point of its kind must give it.
    pub is_required: bool,
    /// What it means, for the agent.
    pub about: String,
}

/// What a key holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    /// A text.
    Text,
    /// The name of a point of its kind, which flow gives when the point leaves it out: a new point. Given, it is the
    /// name of a point of its kind already reported, and no other point of its kind has it in the report.
    Id,
    /// A list of texts.
    Texts,
    /// The id of a point of this kind, which a report that ended its task gave before.
    Ref(String),
    /// A list of ids of points of this kind, which reports that ended their task gave before.
    Refs(String),
    /// One of these texts, two or more.
    OneOf(Vec<String>),
}

/// A kind of point as the file writes it, under `[points.<kind>]`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct KindFile {
    about: String,
    #[serde(default)]
    keys: BTreeMap<String, Spanned<String>>,
    /// The rules that each point of the kind must hold, by the message that tells one that does not.
    #[serde(default)]
    check: BTreeMap<String, Spanned<String>>,
}

/// A rule of a kind of point, as the file writes it: its kind, its message and its expression.
pub(super) type CheckFile = (String, String, Spanned<String>);

/// What a form must be, for the workflow to mend it.
const FORM: &str = "the form of a key is `text`, `id`, `texts`, `ref <kind>`, `refs <kind>`, or its values, as \
                    `high | low`, with `?` when it can be left out, then `:` and what it means";

impl Points {
    /// The kinds of `file`, whose problems go to `finder`, and `question`, then the rules of their points.
    pub(super) fn read(
        file: BTreeMap<String, Spanned<KindFile>>,
        finder: &mut Finder<'_>,
    ) -> (Self, Vec<CheckFile>) {
        let mut kinds = BTreeMap::from([(QUESTION.to_owned(), question())]);
        let mut checks = Vec::new();
        // The keys that name a point, each with its place and its name, checked once every kind is read.
        let mut refs = Vec::new();

        for (name, kind) in file {
            let at = kind.span().start;
            let kind = kind.into_inner();

            if name == QUESTION {
                finder.add(
                    at,
                    "`question` is flow's own kind of point: a workflow does not declare it",
                );
                continue;
            }

            let keys = kind.keys.into_iter().filter_map(|(key, spec)| {
                let at = spec.span().start;

                if key == "kind" {
                    finder.add(at, "`kind` is flow's own key of a point");
                    return None;
                }

                match Key::parse(spec.get_ref()) {
                    Some(spec) if spec.form == Form::Id && !spec.is_required => {
                        finder.add(
                            at,
                            format!(
                                "{key:?}: an `id` can always be left out, as flow gives it: write `id`"
                            ),
                        );
                        None
                    }
                    Some(spec) => {
                        if let Form::Ref(named) | Form::Refs(named) = &spec.form {
                            refs.push((at, key.clone(), named.clone()));
                        }

                        Some((key, spec))
                    }
                    None => {
                        finder.add(at, format!("{key:?}: {FORM}"));
                        None
                    }
                }
            });
            let keys: BTreeMap<String, Key> = keys.collect();
            let ids = keys.values().filter(|key| key.form == Form::Id).count();

            if ids > 1 {
                finder.add(
                    at,
                    format!(
                        "{name:?} has {ids} keys of the form `id`: a kind has one at most, the name of its points"
                    ),
                );
            }

            for (message, rule) in kind.check {
                checks.push((name.clone(), message, rule));
            }

            kinds.insert(
                name,
                Kind {
                    about: kind.about,
                    keys,
                    prefix: None,
                },
            );
        }

        for (at, key, named) in refs {
            if kinds.get(&named).and_then(Kind::id_key).is_none() {
                finder.add(
                    at,
                    format!("{key:?}: no kind {named:?} with a key of the form `id`"),
                );
            }
        }

        give_prefixes(&mut kinds);

        (Self(kinds), checks)
    }

    /// The kinds, by name.
    pub fn kinds(&self) -> &BTreeMap<String, Kind> {
        &self.0
    }

    /// Every problem of `points`, the points of a report: a kind, a key or a value that is not declared, and a required
    /// key left out. A key of the form `id` can be left out, as flow gives it: see [`Points::give_ids`].
    pub fn problems(&self, points: &[Point]) -> Vec<String> {
        let mut problems = Vec::new();

        for (i, point) in points.iter().enumerate() {
            let place = self.place(i, point);
            let Some(kind) = self.0.get(&point.kind) else {
                let kinds: Vec<&str> = self.0.keys().map(String::as_str).collect();

                problems.push(format!(
                    "point {}: no kind {:?}, as the kinds are {}",
                    i + 1,
                    point.kind,
                    kinds.join(", ")
                ));
                continue;
            };

            for (key, said) in &point.keys {
                let Some(declared) = kind.keys.get(key) else {
                    problems.push(format!("{place}: no key {key:?}"));
                    continue;
                };

                if let Some(problem) = declared.form.problem(said) {
                    problems.push(format!("{place}: {key:?} {problem}"));
                }
            }

            let left_out = kind.keys.iter().filter(|(key, declared)| {
                declared.is_required && declared.form != Form::Id && !point.keys.contains_key(*key)
            });

            for (key, _) in left_out {
                problems.push(format!("{place}: {key:?} is left out"));
            }
        }

        problems
    }

    /// Gives its id to each point of `report`, which comes after `journal`, whose kind has a key of the form `id` that
    /// it leaves out: the prefix of its kind, then 1 and the greatest number of the ids of that form of its kind, in
    /// the reports of `journal` that a guard reads, done or that had nothing to do, and in those given before it. An id
    /// that a point gives must be that of a point of its kind in those reports too. A report that asks or fails keeps
    /// the ids that its agent wrote, unchecked, so none of them counts: flow gives none in it, so none was shown.
    ///
    /// Only in a report that a guard reads, done or that had nothing to do, as the rules of the kinds: one that asks or
    /// fails is kept as the agent gave it, so that an agent can always ask.
    ///
    /// Gives the ids given, in the order of the points, and every problem: an id given that names no point, and a new
    /// point when no number is left.
    pub fn give_ids(&self, report: &mut Report, journal: &[Entry]) -> (Vec<Given>, Vec<String>) {
        let (mut given, mut problems) = (Vec::new(), Vec::new());
        let mut greatest: BTreeMap<String, u64> = BTreeMap::new();

        if !is_finished(report.outcome) {
            return (given, problems);
        }

        for (i, point) in report.points.iter_mut().enumerate() {
            let Some(kind) = self.0.get(&point.kind) else {
                continue;
            };
            let (Some(key), Some(prefix)) = (kind.id_key(), &kind.prefix) else {
                continue;
            };

            match point.keys.get(key) {
                None => {
                    let n = greatest
                        .entry(point.kind.clone())
                        .or_insert_with(|| greatest_id(journal, &point.kind, key, prefix));

                    // An id of the greatest number would be taken again.
                    let Some(next) = n.checked_add(1) else {
                        problems.push(format!(
                            "{}: no number is left for a new {}",
                            self.place(i, point),
                            point.kind
                        ));
                        continue;
                    };

                    *n = next;

                    let id = format!("{prefix}{next}");

                    point.keys.insert(key.to_owned(), Said::Text(id.clone()));
                    given.push(Given { point: i, id });
                }
                Some(Said::Text(id))
                    if !known_ids(journal, &point.kind, key).contains(&id.as_str()) =>
                {
                    problems.push(format!(
                        "{}: no {} has the id {id:?}: leave `{key}` out for a new one, and flow gives it",
                        self.place(i, point),
                        point.kind
                    ));
                }
                // A list is a problem of its form.
                Some(_) => {}
            }
        }

        (given, problems)
    }

    /// Every problem of the keys `ref <kind>` and `refs <kind>` of `report`, as its agent wrote it, which comes after
    /// `journal`, so that a problem names a point as the agent can write it again: each value
    /// must be the id of a point of that kind in a report of `journal` that a guard reads, not of `report`, whose new
    /// ids exist only by it. flow never decides that two points are the same thing: it checks only that the name
    /// exists.
    ///
    /// Only in a report that a guard reads, done or that had nothing to do, as [`Points::give_ids`].
    pub fn check_refs(&self, report: &Report, journal: &[Entry]) -> Vec<String> {
        let mut problems = Vec::new();

        if !is_finished(report.outcome) {
            return problems;
        }

        for (i, point) in report.points.iter().enumerate() {
            let Some(kind) = self.0.get(&point.kind) else {
                continue;
            };

            for (key, declared) in &kind.keys {
                let (Form::Ref(named) | Form::Refs(named)) = &declared.form else {
                    continue;
                };
                // A value of the other shape is a problem of its form, which `problems` tells.
                let values = match (&declared.form, point.keys.get(key)) {
                    (Form::Ref(_), Some(Said::Text(value))) => std::slice::from_ref(value),
                    (Form::Refs(_), Some(Said::Texts(values))) => values.as_slice(),
                    _ => continue,
                };
                // The workflow is read: a kind that a key names exists, and has a key `id`.
                let Some(id_key) = self.0.get(named).and_then(Kind::id_key) else {
                    continue;
                };
                let ids = known_ids(journal, named, id_key);

                for value in values.iter().filter(|value| !ids.contains(&value.as_str())) {
                    let known = match ids.as_slice() {
                        [] => "as there is none".to_owned(),
                        ids => format!("as their ids are {}", ids.join(", ")),
                    };

                    problems.push(format!(
                        "{}: {key:?} names no {named} {value:?}, {known}",
                        self.place(i, point)
                    ));
                }
            }
        }

        problems
    }

    /// What tells that the point `i` of `points`, from 0, has a key of the form `id` that a point of its kind before it
    /// has.
    pub(super) fn taken(&self, i: usize, points: &[Point]) -> Option<String> {
        let point = &points[i];
        let key = self.0.get(&point.kind)?.id_key()?;
        let said = point.keys.get(key)?;
        let before = points[..i].iter();

        before
            .filter(|other| other.kind == point.kind)
            .any(|other| other.keys.get(key) == Some(said))
            .then(|| {
                format!(
                    "{}: {key:?} is the {key} of another {}",
                    self.place(i, point),
                    point.kind
                )
            })
    }

    /// Where `point`, the point `i` of a report from 0, is, for a problem of it: with its `id` when its kind has one.
    pub(super) fn place(&self, i: usize, point: &Point) -> String {
        let place = format!("point {}, a {}", i + 1, point.kind);
        let id = self
            .0
            .get(&point.kind)
            .and_then(|kind| point.text(kind.id_key()?));

        match id {
            Some(id) => format!("{place} {id:?}"),
            None => place,
        }
    }

    /// What the agent reads of them, after its own system prompt.
    pub fn prompt(&self) -> String {
        let mut text = "# The points of your report\n\nEach point of your report has a `kind`, and the keys of \
                        its kind. A key marked \"optional\" can be left out, and the others are required.\n"
            .to_owned();

        for (name, kind) in &self.0 {
            let _ = write!(text, "\n- `{name}`: {}\n", kind.about);

            for (key, declared) in &kind.keys {
                let form = match &declared.form {
                    Form::Text => "a text".to_owned(),
                    Form::Id => format!(
                        "optional: leave it out for a new `{name}`, and flow gives it; or the id of a `{name}` \
                         already reported in a report that ended its task, when it is the same one"
                    ),
                    Form::Texts => "a list of texts".to_owned(),
                    Form::Ref(named) => format!(
                        "the id of a `{named}` already reported in a report that ended its task"
                    ),
                    Form::Refs(named) => format!(
                        "a list of ids of `{named}` points already reported in reports that ended their task"
                    ),
                    Form::OneOf(values) => {
                        let values: Vec<String> =
                            values.iter().map(|value| format!("`{value}`")).collect();

                        values.join(" or ")
                    }
                };
                let optional = if declared.is_required || declared.form == Form::Id {
                    ""
                } else {
                    ", optional"
                };

                let _ = writeln!(text, "  - `{key}` ({form}{optional}): {}", declared.about);
            }
        }

        text
    }
}

impl Kind {
    /// The name of its key of the form `id`, when it has one.
    pub fn id_key(&self) -> Option<&str> {
        let (name, _) = self.keys.iter().find(|(_, key)| key.form == Form::Id)?;

        Some(name)
    }
}

/// Gives its prefix to each kind of `kinds` with a key of the form `id`: the shortest head of its name, in capitals,
/// that no other such kind has of the same length, such as `F` for `finding` alone, or `FI` and `FA` with `family`. A
/// name shorter than that length is taken whole: `FIX` and `FIXE` for `fix` and `fixed`.
fn give_prefixes(kinds: &mut BTreeMap<String, Kind>) {
    let names: Vec<Vec<char>> = kinds
        .iter()
        .filter(|(_, kind)| kind.id_key().is_some())
        .map(|(name, _)| name.to_uppercase().chars().collect())
        .collect();
    let longest = names.iter().map(Vec::len).max().unwrap_or(0);
    let head = |name: &[char], len: usize| name[..len.min(name.len())].to_vec();

    for (name, kind) in kinds.iter_mut() {
        if kind.id_key().is_none() {
            continue;
        }

        let name: Vec<char> = name.to_uppercase().chars().collect();
        let apart = |len: &usize| {
            let mut others = names.iter().filter(|other| **other != name);

            others.all(|other| head(other, *len) != head(&name, *len))
        };
        // At the longest length, two names that differ in capitals are each whole, so apart. Two that do not, such as
        // `fix` and `Fix`, share their prefix, which does no harm: each kind numbers its own ids.
        let len = (1..=longest).find(apart).unwrap_or(name.len());

        kind.prefix = Some(head(&name, len).into_iter().collect());
    }
}

/// The greatest number of the ids of the form `<prefix><digits>` that the points of `kind` give in `key`, in the
/// reports of `journal` that a guard reads, or 0.
fn greatest_id(journal: &[Entry], kind: &str, key: &str, prefix: &str) -> u64 {
    let ids = reports(journal)
        .flat_map(|(_, report)| &report.points)
        .filter(|point| point.kind == kind)
        .filter_map(|point| point.text(key)?.strip_prefix(prefix));
    let numbers = ids
        .filter(|digits| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .filter_map(|digits| digits.parse::<u64>().ok());

    numbers.max().unwrap_or(0)
}

/// The ids that the points of `kind` give in `key`, in the reports of `journal` that a guard reads, each once, in the
/// order they came.
fn known_ids<'a>(journal: &'a [Entry], kind: &str, key: &str) -> Vec<&'a str> {
    let points = reports(journal).flat_map(|(_, report)| &report.points);
    let mut ids = Vec::new();

    for id in points
        .filter(|point| point.kind == kind)
        .filter_map(|point| point.text(key))
    {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }

    ids
}

impl Key {
    /// The key that `spec` declares, as `high | low?: How much it weighs.`, or `None` when it is wrong.
    fn parse(spec: &str) -> Option<Self> {
        let (form, about) = spec.split_once(':')?;
        let (form, about) = (form.trim(), about.trim());
        let (form, is_required) = match form.strip_suffix('?') {
            Some(form) => (form.trim_end(), false),
            None => (form, true),
        };
        let form = match form {
            "text" => Form::Text,
            "id" => Form::Id,
            "texts" => Form::Texts,
            form if let Some(named) = form.strip_prefix("ref ") => Form::Ref(kind_named(named)?),
            form if let Some(named) = form.strip_prefix("refs ") => Form::Refs(kind_named(named)?),
            values => {
                let values: Vec<String> = values
                    .split('|')
                    .map(|value| value.trim().to_owned())
                    .collect();
                let unique: BTreeSet<&String> = values.iter().collect();

                // One value alone is a form mistyped, such as `txt`.
                if values.len() < 2
                    || unique.len() < values.len()
                    || values.iter().any(String::is_empty)
                {
                    return None;
                }

                Form::OneOf(values)
            }
        };

        (!about.is_empty()).then(|| Self {
            form,
            is_required,
            about: about.to_owned(),
        })
    }
}

/// The kind that a form `ref <kind>` or `refs <kind>` names, a single word, or `None` when it is wrong.
fn kind_named(named: &str) -> Option<String> {
    let named = named.trim();
    let is_word = !named.is_empty() && !named.contains(char::is_whitespace) && !named.contains('|');

    is_word.then(|| named.to_owned())
}

impl Form {
    /// What is wrong with `said` for a key of this form, or `None`.
    fn problem(&self, said: &Said) -> Option<String> {
        match (self, said) {
            (Self::Text | Self::Id | Self::Ref(_), Said::Text(_))
            | (Self::Texts | Self::Refs(_), Said::Texts(_)) => None,
            (Self::Text | Self::Id | Self::Ref(_), Said::Texts(_)) => {
                Some("is a text, not a list".to_owned())
            }
            (Self::Texts | Self::Refs(_), Said::Text(_)) => Some("is a list of texts".to_owned()),
            (Self::OneOf(values), Said::Text(text)) if values.contains(text) => None,
            (Self::OneOf(values), _) => Some(format!("is one of {}", values.join(" | "))),
        }
    }
}

/// `question`, flow's own: an agent asks the maintainer with it, or another task.
fn question() -> Kind {
    let key = |form, is_required, about: &str| Key {
        form,
        is_required,
        about: about.to_owned(),
    };

    Kind {
        about: "What you cannot settle alone. To the maintainer, only in a report whose outcome is \
                `needs_decision`. To another task, one that your task may ask, only in a report whose outcome is \
                `needs_answer`, where each question names that task in `to`."
            .to_owned(),
        keys: BTreeMap::from([
            ("text".to_owned(), key(Form::Text, true, "The question, which stands on its own.")),
            (
                TO.to_owned(),
                key(Form::Text, false, "The task that answers, in a report `needs_answer` only."),
            ),
            ("options".to_owned(), key(Form::Texts, true, "The choices, the recommended one first.")),
            (
                "detail".to_owned(),
                key(Form::Text, false, "Why it arises, and what each choice gives and costs."),
            ),
        ]),
        prefix: None,
    }
}
