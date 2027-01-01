//! The prompt of a task, and the values that flow puts in it.

use serde::Serialize;

use super::expression::{Checker, Expression};
use super::values::{At, EvalError, Values};
use super::{Memory, Workflow};
use crate::journal::{Entry, asked, times_asked, words_of_restart};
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
    /// The names of the earlier runs of the same repository and subject, oldest first, the cleaned ones too, as
    /// `task_journal` takes them.
    pub earlier: Vec<String>,
}

/// The prompt of a task: a text, with a CEL expression between each `{{` and `}}`.
#[derive(Debug)]
pub struct Prompt {
    pieces: Vec<Piece>,
    /// The task that it is the prompt of, in its workflow: flow tells it the question that it is asked, or whom it may
    /// ask.
    task: Option<String>,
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
        finder.finish(Self { pieces, task: None })
    }

    /// The prompt as the one of the task `task` of its workflow.
    #[must_use]
    pub fn of(mut self, task: &str) -> Self {
        self.task = Some(task.to_owned());
        self
    }

    /// The text to send, for a run of `workflow` at the end of `journal`. A text goes in as it is, and anything else as
    /// JSON. What goes in is never read again for a `{{`. Whatever the prompt says, flow says after it what the agent
    /// must know of why it is there: the questions that the agent of another task asks its task, or else, when the
    /// maintainer sent the run to its state, their words. Then, for a task that may ask others, whom it may ask. To the
    /// text of a task with no agent, flow adds nothing. `memory` follows `journal` first: a [`Memory`] follows one
    /// journal of one workflow, and a shorter journal makes it start again.
    ///
    /// # Errors
    ///
    /// When an expression has no value.
    pub fn fill(
        &self,
        workflow: &Workflow,
        journal: &[Entry],
        memory: &mut Memory,
        facts: &Facts,
    ) -> Result<String, EvalError> {
        memory.follow(journal);

        let mut values = Values::new(workflow, memory, At::Prompt).with_run(facts);
        let mut filled = String::new();

        for piece in &self.pieces {
            match piece {
                Piece::Text(text) => filled.push_str(text),
                Piece::Value(expression) => filled.push_str(&text_of(expression, &mut values)?),
            }
        }

        // All of it is published: what an agent must know would be in the description.
        if self
            .task
            .as_deref()
            .is_some_and(|task| workflow.is_published(task))
        {
            return Ok(filled);
        }

        if let Some(question) = self.question(journal) {
            return Ok(format!("{}\n\n{question}", filled.trim_end()));
        }

        if let Some(words) = words_of_restart(journal, workflow) {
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

        if let Some(colleagues) = self.colleagues(workflow, journal) {
            filled = format!("{}\n\n{colleagues}", filled.trim_end());
        }

        Ok(filled)
    }

    /// What flow adds for a task that may ask others: each one, what it is for, and how many times it may still be asked
    /// in this turn. `None` when the task of the prompt asks nobody.
    fn colleagues(&self, workflow: &Workflow, journal: &[Entry]) -> Option<String> {
        let task = workflow.tasks.get(self.task.as_deref()?)?;

        if task.asks.is_empty() {
            return None;
        }

        let mut text = "You may ask these tasks of the workflow while you do yours, when you see fit: report \
                        `needs_answer`, with `question` points whose `to` names the task, and stop. Its answer is your \
                        next message, and you go on with your task.\n"
            .to_owned();

        for (to, &most) in &task.asks {
            let left = match most.saturating_sub(times_asked(journal, to)) {
                0 => "none left in this turn".to_owned(),
                1 => "1 time left in this turn".to_owned(),
                left => format!("{left} times left in this turn"),
            };
            let about = workflow
                .tasks
                .get(to)
                .and_then(|task| task.about.as_deref());

            text.push_str(&format!("\n- `{to}` ({left})"));

            if let Some(about) = about {
                text.push_str(&format!(": {about}"));
            }
        }

        text.push('\n');
        Some(text)
    }

    /// What flow adds for the task that another one asks: which one asks, and its questions. `None` when no question
    /// under way is for the task of the prompt.
    fn question(&self, journal: &[Entry]) -> Option<String> {
        let (to, report) = asked(journal)?;

        if self.task.as_deref() != Some(to) {
            return None;
        }

        let questions = serde_json::to_string(&report.points).expect("points are texts");

        Some(format!(
            "The agent of the task `{}` asks you this while it does it: no step of the run led here. Your report is \
             your answer, and flow gives it to that agent, which goes on with its task. Its `summary` answers, and \
             its points go with it.\n\n{questions}\n",
            report.task
        ))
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
