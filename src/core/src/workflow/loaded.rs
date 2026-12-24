//! A workflow with the texts of its agents, from its folder.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path};

use flow_api::{WorkflowFigures, WorkflowSummary};

use super::{Prompt, Workflow};

/// The file of a workflow, in its folder.
const FILE: &str = "workflow.toml";

/// A workflow with all that its agents read, from its folder.
#[derive(Debug)]
pub struct Loaded {
    /// The workflow, from `workflow.toml`.
    pub workflow: Workflow,
    /// The prompt of each task, by the name of the task.
    pub prompts: BTreeMap<String, Prompt>,
    /// What is added to the system prompt of each agent, by the name of the agent: its files, then the kinds of points of
    /// the workflow.
    pub systems: BTreeMap<String, String>,
}

/// What is wrong in the files of a workflow, one or more, each with its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError(Vec<String>);

/// The workflows of the folder `workflows`, by name, those that flow refuses too. It blocks on the disk.
///
/// # Errors
///
/// When the folder cannot be read.
pub fn list(workflows: &Path) -> io::Result<Vec<WorkflowSummary>> {
    let mut all = Vec::new();

    for entry in fs::read_dir(workflows)? {
        let entry = entry?;
        let folder = entry.path();

        // Such as `shared`, which has the texts of several.
        if !folder.join(FILE).exists() {
            continue;
        }

        let (description, figures, refused) = match Loaded::open(&folder) {
            Ok(loaded) => {
                let figures = figures(&loaded.workflow);

                (Some(loaded.workflow.description), Some(figures), None)
            }
            Err(error) => (None, None, Some(error.to_string())),
        };

        all.push(WorkflowSummary {
            name: entry.file_name().to_string_lossy().into_owned(),
            description,
            refused,
            figures,
        });
    }

    all.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(all)
}

/// The numbers of `workflow` that its summary gives.
fn figures(workflow: &Workflow) -> WorkflowFigures {
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let asks = workflow.tasks.values().flat_map(|task| task.asks.keys());
    let asked: BTreeSet<&String> = asks.collect();

    WorkflowFigures {
        states: count(workflow.states.len()),
        agents: count(workflow.agents.len()),
        asked: count(asked.len()),
    }
}

/// The workflow `name` of the folder `workflows`, or `None` when it has none of that name: `name` must be one of its
/// folders, with a `workflow.toml`. It blocks on the disk.
///
/// # Errors
///
/// When the disk cannot tell whether that `workflow.toml` is there.
pub fn find(workflows: &Path, name: &str) -> io::Result<Option<Result<Loaded, LoadError>>> {
    let mut parts = Path::new(name).components();
    let folder = workflows.join(name);
    let is_folder = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );

    if !is_folder || !folder.join(FILE).try_exists()? {
        return Ok(None);
    }

    Ok(Some(Loaded::open(&folder)))
}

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
        let workflow = read(FILE)
            .and_then(|text| Workflow::parse(&text).map_err(|problems| in_file(FILE, problems)))
            .map_err(LoadError)?;
        let mut wrong = Vec::new();
        let mut prompts = BTreeMap::new();
        let mut systems = BTreeMap::new();

        for (name, task) in &workflow.tasks {
            let prompt = read(&task.prompt).and_then(|text| {
                Prompt::parse(&text, &workflow).map_err(|problems| in_file(&task.prompt, problems))
            });

            match prompt {
                Ok(prompt) => drop(prompts.insert(name.clone(), prompt.of(name))),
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

            // Its report is the same for every workflow: its points are not.
            let files = texts.join("\n");
            let system = match files.trim_end() {
                "" => workflow.points.prompt(),
                files => format!("{files}\n\n{}", workflow.points.prompt()),
            };

            systems.insert(name.clone(), system);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_asked_by_two_counts_once() {
        let workflow = Workflow::parse(
            r#"description = "d"
first = "Lead"

[state.Lead]
do = "lead"
next = [{ id = "L1", to = "Plan" }]

[state.Plan]
do = "plan"
next = [{ id = "P1", to = "End" }]

[state.End]

[agents]
lead = { cli = "claude", model = "opus", effort = "high" }
dev = { cli = "claude", model = "opus", effort = "high" }

[tasks]
lead = { prompt = "lead.md", agent = "lead", asks = { code = 3, check = 1 } }
plan = { prompt = "plan.md", agent = "lead", asks = { code = 2 } }
code = { prompt = "code.md", agent = "dev" }
check = { prompt = "check.md", agent = "dev" }

[points.finding]
about = "Something to fix."
keys = { id = "text: Its name." }
"#,
        )
        .expect("a valid workflow");

        assert_eq!(
            figures(&workflow),
            WorkflowFigures {
                states: 3,
                agents: 2,
                asked: 2,
            }
        );
    }
}
