//! The kinds of points that a workflow declares, and `question`, flow's own: what a report may tell, and what its agent
//! reads of them in its system prompt.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use flow_api::{Point, Said};
use serde::Deserialize;
use toml::Spanned;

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
    /// A text that no other point of its kind has in the report.
    Id,
    /// A list of texts.
    Texts,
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
const FORM: &str = "the form of a key is `text`, `id`, `texts`, or its values, as `high | low`, with `?` when it can \
                    be left out, then `:` and what it means";

impl Points {
    /// The kinds of `file`, whose problems go to `finder`, and `question`, then the rules of their points.
    pub(super) fn read(
        file: BTreeMap<String, Spanned<KindFile>>,
        finder: &mut Finder<'_>,
    ) -> (Self, Vec<CheckFile>) {
        let mut kinds = BTreeMap::from([(QUESTION.to_owned(), question())]);
        let mut checks = Vec::new();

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
                    Some(spec) => Some((key, spec)),
                    None => {
                        finder.add(at, format!("{key:?}: {FORM}"));
                        None
                    }
                }
            });
            let keys = keys.collect();

            for (message, rule) in kind.check {
                checks.push((name.clone(), message, rule));
            }

            kinds.insert(
                name,
                Kind {
                    about: kind.about,
                    keys,
                },
            );
        }

        (Self(kinds), checks)
    }

    /// The kinds, by name.
    pub fn kinds(&self) -> &BTreeMap<String, Kind> {
        &self.0
    }

    /// Every problem of `points`, the points of a report: a kind, a key or a value that is not declared, and a required
    /// key left out.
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

            let left_out = kind
                .keys
                .iter()
                .filter(|(key, declared)| declared.is_required && !point.keys.contains_key(*key));

            for (key, _) in left_out {
                problems.push(format!("{place}: {key:?} is left out"));
            }
        }

        problems
    }

    /// What tells that the point `i` of `points`, from 0, has a key of the form `id` that a point of its kind before it
    /// has.
    pub(super) fn taken(&self, i: usize, points: &[Point]) -> Vec<String> {
        let point = &points[i];
        let Some(kind) = self.0.get(&point.kind) else {
            return Vec::new();
        };
        let ids = kind.keys.iter().filter(|(_, key)| key.form == Form::Id);
        let taken = ids.filter(|(key, _)| {
            let said = point.keys.get(*key);

            said.is_some()
                && points[..i]
                    .iter()
                    .any(|other| other.kind == point.kind && other.keys.get(*key) == said)
        });
        let place = self.place(i, point);

        taken
            .map(|(key, _)| format!("{place}: {key:?} is the {key} of another {}", point.kind))
            .collect()
    }

    /// Where `point`, the point `i` of a report from 0, is, for a problem of it: with its `id` when its kind has one.
    pub(super) fn place(&self, i: usize, point: &Point) -> String {
        let place = format!("point {}, a {}", i + 1, point.kind);
        let id = self.0.get(&point.kind).and_then(|kind| {
            let (key, _) = kind.keys.iter().find(|(_, key)| key.form == Form::Id)?;

            point.text(key)
        });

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
                    Form::Id => format!("a text that no other `{name}` of the report has"),
                    Form::Texts => "a list of texts".to_owned(),
                    Form::OneOf(values) => {
                        let values: Vec<String> =
                            values.iter().map(|value| format!("`{value}`")).collect();

                        values.join(" or ")
                    }
                };
                let optional = if declared.is_required {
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

impl Form {
    /// What is wrong with `said` for a key of this form, or `None`.
    fn problem(&self, said: &Said) -> Option<String> {
        match (self, said) {
            (Self::Text | Self::Id, Said::Text(_)) | (Self::Texts, Said::Texts(_)) => None,
            (Self::Text | Self::Id, Said::Texts(_)) => Some("is a text, not a list".to_owned()),
            (Self::Texts, Said::Text(_)) => Some("is a list of texts".to_owned()),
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
    }
}
