//! The prompt of a task, and the values that flow puts in it.

use serde::Serialize;

use super::Workflow;
use super::expression::{Checker, Expression};
use super::values::{At, EvalError, Values};
use crate::journal::{Entry, words_of_restart};
use crate::problems::{Finder, Problems};

const OPEN: &str = "{{";
const CLOSE: &str = "}}";

/// What only flow knows of a run. The prompts read it, and the guards do not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Facts {
    /// The repository, as the forge names it, such as `4thlabs/flow`.
    pub repo: String,
    /// The short name of what the run works on, such as `#12`.
    pub subject: String,
    /// What the maintainer asks: an issue to read, their own words, or both.
    pub brief: String,
    /// The folder where the agents work.
    pub worktree: String,
    /// Its branch.
    pub branch: String,
    /// The full hash of its `HEAD`.
    pub head: String,
    /// A new folder, for what the agent of the task writes outside of the worktree.
    pub scratch: String,
    /// The language of the maintainer.
    pub language: String,
    /// Whether the task starts in a new conversation, which knows nothing of the run: its agent has a new one for each
    /// task, or lost the one that it kept.
    pub stateless: bool,
}

/// The prompt of a task: a text, with a CEL expression between each `{{` and `}}`.
#[derive(Debug)]
pub struct Prompt {
    pieces: Vec<Piece>,
}

#[derive(Debug)]
enum Piece {
    Text(String),
    Value(Expression),
}

impl Prompt {
    /// Reads a prompt from `text`, whose expressions use the `let` of `workflow`.
    ///
    /// # Errors
    ///
    /// Every wrong expression of the text, and a `{{` with no `}}`.
    pub fn parse(text: &str, workflow: &Workflow) -> Result<Self, Problems> {
        let mut finder = Finder::new(text);
        let mut checker = Checker::for_prompt(workflow);
        let mut pieces = Vec::new();
        let mut rest = text;

        while let Some((before, after)) = rest.split_once(OPEN) {
            let at = text.len() - after.len();
            let Some((source, next)) = after.split_once(CLOSE) else {
                finder.add(at, format!("`{OPEN}` with no `{CLOSE}`"));
                break;
            };

            pieces.push(Piece::Text(before.to_owned()));
            rest = next;

            let source = source.trim().to_owned();

            if let Some(value) = Expression::compile_at(at, source, &mut finder) {
                checker.check_value(at, &value, &mut finder);
                pieces.push(Piece::Value(value));
            }
        }

        pieces.push(Piece::Text(rest.to_owned()));
        finder.finish(Self { pieces })
    }

    /// The text to send, for a run of `workflow` at the end of `journal`. A text goes in as it is, and anything else as
    /// JSON. What goes in is never read again for a `{{`. When the maintainer sent the run to its state, flow says it
    /// after it, with their words, whatever the prompt says: the agent must know why it is there.
    ///
    /// # Errors
    ///
    /// When an expression has no value.
    pub fn fill(
        &self,
        workflow: &Workflow,
        journal: &[Entry],
        facts: &Facts,
    ) -> Result<String, EvalError> {
        let mut values = Values::new(workflow, journal, At::Prompt).with_run(facts);
        let mut filled = String::new();

        for piece in &self.pieces {
            match piece {
                Piece::Text(text) => filled.push_str(text),
                Piece::Value(expression) => filled.push_str(&text_of(expression, &mut values)?),
            }
        }

        if let Some(words) = words_of_restart(journal) {
            let said = match words {
                "" => "They said nothing.".to_owned(),
                words => format!("They said: {words}"),
            };

            filled = format!(
                "{}\n\nThe maintainer sent the run to this task: no step of it led here, and what is above is what \
                 the run holds so far. {said}\n",
                filled.trim_end()
            );
        }

        Ok(filled)
    }
}

/// The value of `expression`, as a prompt shows it.
fn text_of(expression: &Expression, values: &mut Values<'_>) -> Result<String, EvalError> {
    let value = values.get(expression)?;

    if let cel::Value::String(text) = &value {
        return Ok(text.to_string());
    }

    let json = value.json().map_err(|error| EvalError {
        source: expression.source().to_owned(),
        why: error.to_string(),
    })?;

    Ok(json.to_string())
}
