//! A workflow with the texts of its agents, from its folder.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::fs;
use std::path::Path;

use super::{Prompt, Workflow};

/// A workflow with all that its agents read, from its folder.
#[derive(Debug)]
pub struct Loaded {
    /// The workflow, from `workflow.toml`.
    pub workflow: Workflow,
    /// The prompt of each task, by the name of the task.
    pub prompts: BTreeMap<String, Prompt>,
    /// What is added to the system prompt of each agent, by the name of the agent. Empty when there is nothing.
    pub systems: BTreeMap<String, String>,
}

/// What is wrong in the files of a workflow, one or more, each with its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError(Vec<String>);

impl Loaded {
    /// Reads the workflow of `folder`. It blocks on the disk.
    ///
    /// # Errors
    ///
    /// Every problem of `workflow.toml`, or else every problem of the files that it names.
    pub fn open(folder: &Path) -> Result<Self, LoadError> {
        let read = |file: &str| {
            let path = folder.join(file);

            fs::read_to_string(&path).map_err(|error| vec![format!("{}: {error}", path.display())])
        };
        let in_file = |file: &str, problems: crate::Problems| {
            let file = folder.join(file);
            let problems = problems.iter();

            problems
                .map(|problem| format!("{}:{problem}", file.display()))
                .collect::<Vec<_>>()
        };
        let workflow = read("workflow.toml")
            .and_then(|text| {
                Workflow::parse(&text).map_err(|problems| in_file("workflow.toml", problems))
            })
            .map_err(LoadError)?;
        let mut wrong = Vec::new();
        let mut prompts = BTreeMap::new();
        let mut systems = BTreeMap::new();

        for (name, task) in &workflow.tasks {
            let prompt = read(&task.prompt).and_then(|text| {
                Prompt::parse(&text, &workflow).map_err(|problems| in_file(&task.prompt, problems))
            });

            match prompt {
                Ok(prompt) => drop(prompts.insert(name.clone(), prompt)),
                Err(problems) => wrong.extend(problems),
            }
        }

        for (name, agent) in &workflow.agents {
            let mut texts = Vec::new();

            for file in &agent.system {
                match read(file) {
                    Ok(text) => texts.push(text),
                    Err(problems) => wrong.extend(problems),
                }
            }

            systems.insert(name.clone(), texts.join("\n"));
        }

        if !wrong.is_empty() {
            wrong.sort();
            wrong.dedup();

            return Err(LoadError(wrong));
        }

        Ok(Self {
            workflow,
            prompts,
            systems,
        })
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("\n"))
    }
}

impl Error for LoadError {}
