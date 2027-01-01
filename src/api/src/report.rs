//! The report that ends every task, the same for every workflow. Its docs go to the agents, with its JSON Schema.

use std::collections::BTreeMap;
use std::fmt;

use schemars::JsonSchema;
use serde::de::{self, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

/// What an agent reports at the end of its task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// The name of the task.
    pub task: String,
    /// How the task ended.
    pub outcome: Outcome,
    /// The full hash of the worktree's `HEAD` when the report is written.
    pub head: String,
    /// What was done or found, in plain sentences.
    pub summary: String,
    /// What the report tells, point by point: `[]` when there is none.
    pub points: Vec<Point>,
}

/// How a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The task is done.
    Done,
    /// What the task asks was already so, and nothing changed.
    NothingToDo,
    /// The agent cannot go on without the maintainer, and asks them in its `question` points.
    NeedsDecision,
    /// The agent asks another task of its workflow, one that its task may ask, in its `question` points: each names
    /// that task with `to`.
    NeedsAnswer,
    /// The task cannot be done: the summary says why.
    Failed,
}

impl Outcome {
    /// Whether a task that ended so is over: a guard sees its report, and the memory of the run takes its points. The
    /// other outcomes are flow's to handle.
    #[must_use]
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Done | Self::NothingToDo)
    }
}

/// One thing that a report tells: `question`, flow's own, or a kind that the workflow declares, with its keys. The
/// system prompt of the agent says each kind and what its keys mean.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Point {
    /// Its kind, such as `question`.
    pub kind: String,
    /// Its keys, as its kind declares them: a text or a list of texts each.
    #[serde(flatten, deserialize_with = "keys_given")]
    pub keys: BTreeMap<String, Said>,
}

/// What a key of a point holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Said {
    /// A text.
    Text(String),
    /// A list of texts, such as the options of a question.
    Texts(Vec<String>),
}

impl Point {
    /// A point of `kind` with `keys`.
    pub fn new<'a>(kind: &str, keys: impl IntoIterator<Item = (&'a str, Said)>) -> Self {
        let keys = keys.into_iter().map(|(key, said)| (key.to_owned(), said));

        Self {
            kind: kind.to_owned(),
            keys: keys.collect(),
        }
    }

    /// The text of `key`, or `None` when it has none.
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.keys.get(key) {
            Some(Said::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// The texts of `key`: none when it has no list.
    pub fn texts(&self, key: &str) -> &[String] {
        match self.keys.get(key) {
            Some(Said::Texts(texts)) => texts,
            _ => &[],
        }
    }
}

impl From<&str> for Said {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

/// The keys of a point. A `null` is a key left out: `has(p.again)` is true for one in CEL, so none reaches the journal.
fn keys_given<'de, D: Deserializer<'de>>(given: D) -> Result<BTreeMap<String, Said>, D::Error> {
    let keys = BTreeMap::<String, Option<Said>>::deserialize(given)?;

    Ok(keys
        .into_iter()
        .filter_map(|(key, said)| Some((key, said?)))
        .collect())
}

impl<'de> Deserialize<'de> for Said {
    fn deserialize<D: Deserializer<'de>>(given: D) -> Result<Self, D::Error> {
        given.deserialize_any(SaidVisitor)
    }
}

struct SaidVisitor;

impl<'de> Visitor<'de> for SaidVisitor {
    type Value = Said;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a text or a list of texts")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Said, E> {
        Ok(Said::Text(text.to_owned()))
    }

    fn visit_string<E: de::Error>(self, text: String) -> Result<Said, E> {
        Ok(Said::Text(text))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut texts: A) -> Result<Said, A::Error> {
        let mut all = Vec::new();

        while let Some(text) = texts.next_element()? {
            all.push(text);
        }

        Ok(Said::Texts(all))
    }
}
