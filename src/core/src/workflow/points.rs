//! The kinds of points that a workflow declares, and `question`, flow's own: what a report may tell, and what its agent
//! reads of them in its system prompt.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use flow_api::{Point, Said};
use serde::Deserialize;
use toml::Spanned;

use crate::problems::Finder;

/// The kind that flow asks the maintainer with: a workflow does not declare it.
pub const QUESTION: &str = "question";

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
}

/// What a form must be, for the workflow to mend it.
const FORM: &str = "the form of a key is `text`, `texts`, or its values, as `high | low`, with `?` when it can be left \
                    out, then `:` and what it means";

impl Points {
    /// The kinds of `file`, whose problems go to `finder`, and `question`.
    pub(super) fn read(file: BTreeMap<String, Spanned<KindFile>>, finder: &mut Finder<'_>) -> Self {
        let mut kinds = BTreeMap::from([(QUESTION.to_owned(), question())]);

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

            kinds.insert(
                name,
                Kind {
                    about: kind.about,
                    keys,
                },
            );
        }

        Self(kinds)
    }

    /// The kinds, by name.
    pub fn kinds(&self) -> &BTreeMap<String, Kind> {
        &self.0
    }

    /// Every problem of `points`, the points of a report: a kind, a key or a value that is not declared, a required key
    /// left out, and an `id` taken twice in a kind whose `id` is required, as a guard names a point by it.
    pub fn problems(&self, points: &[Point]) -> Vec<String> {
        let mut problems = Vec::new();
        let mut ids = BTreeSet::new();

        for (i, point) in points.iter().enumerate() {
            let place = format!("point {}", i + 1);
            let Some(kind) = self.0.get(&point.kind) else {
                let kinds: Vec<&str> = self.0.keys().map(String::as_str).collect();

                problems.push(format!(
                    "{place}: no kind {:?}, as the kinds are {}",
                    point.kind,
                    kinds.join(", ")
                ));
                continue;
            };
            let place = format!("{place}, a {}", point.kind);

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

            let has_id = kind.keys.get("id").is_some_and(|id| id.is_required);

            if let Some(id) = point.text("id")
                && has_id
                && !ids.insert((&point.kind, id))
            {
                problems.push(format!("two points {:?} have the id {id:?}", point.kind));
            }
        }

        problems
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
            (Self::Text, Said::Text(_)) | (Self::Texts, Said::Texts(_)) => None,
            (Self::Text, Said::Texts(_)) => Some("is a text, not a list".to_owned()),
            (Self::Texts, Said::Text(_)) => Some("is a list of texts".to_owned()),
            (Self::OneOf(values), Said::Text(text)) if values.contains(text) => None,
            (Self::OneOf(values), _) => Some(format!("is one of {}", values.join(" | "))),
        }
    }
}

/// `question`, flow's own: it asks the maintainer with it.
fn question() -> Kind {
    let key = |form, is_required, about: &str| Key {
        form,
        is_required,
        about: about.to_owned(),
    };

    Kind {
        about: "What only the maintainer can settle. Only in a report whose outcome is `needs_decision`.".to_owned(),
        keys: BTreeMap::from([
            ("text".to_owned(), key(Form::Text, true, "The question, which stands on its own.")),
            ("options".to_owned(), key(Form::Texts, true, "The choices, the recommended one first.")),
            (
                "detail".to_owned(),
                key(Form::Text, false, "Why it arises, and what each choice gives and costs."),
            ),
        ]),
    }
}
