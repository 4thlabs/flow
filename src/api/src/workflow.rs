//! What the maintainer sees of a workflow.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowSummary {
    /// Its name, which `runs_start` takes.
    pub name: String,
    /// What it is for. Left out when flow refuses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Why flow refuses it, when it does: no run can take it until its files are mended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
    /// Its numbers of states, of agents and of tasks asked. Left out when flow refuses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figures: Option<WorkflowFigures>,
}

/// The numbers of a workflow, which its card shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowFigures {
    /// Its states, those that end the run too.
    pub states: u32,
    /// Its agents.
    pub agents: u32,
    /// The tasks that some task may ask, each once, whoever asks it and however many times.
    pub asked: u32,
}

/// A workflow as its file writes it: what the page draws.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowDetail {
    /// Its name.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// The state where a run starts.
    pub first: String,
    /// The states, by name.
    pub states: Vec<WorkflowState>,
    /// The tasks, by name.
    pub tasks: Vec<WorkflowTask>,
    /// The agents, by name.
    pub agents: Vec<WorkflowAgent>,
    /// The expressions that the guards and the prompts use by their name, by name.
    pub lets: Vec<WorkflowLet>,
}

/// A state of a workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowState {
    /// Its name.
    pub name: String,
    /// The task that a run does there. Left out in a state that ends the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// The agent that does the task. Left out in a state that ends the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The ways out, in the order they are tried. None in a state that ends the run.
    pub next: Vec<WorkflowTransition>,
}

/// A way out of a state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowTransition {
    /// Its name, unique in the workflow.
    pub id: String,
    /// The CEL expression that must hold for it to be taken. Left out in the last one, which is taken otherwise.
    #[serde(default, rename = "if", skip_serializing_if = "Option::is_none")]
    pub guard: Option<String>,
    /// The state it goes to.
    pub to: String,
}

/// A task of a workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowTask {
    /// Its name.
    pub name: String,
    /// The agent that does it.
    pub agent: String,
    /// The tasks that its agent may ask while it does it, by name. Empty when it asks none.
    pub asks: Vec<WorkflowAsk>,
    /// What it is for, to a task that may ask it. Left out when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
}

/// A task that another may ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowAsk {
    /// The task asked.
    pub task: String,
    /// The most times it may be asked in one turn of the task that asks it.
    pub times: u32,
}

/// An agent of a workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowAgent {
    /// Its name.
    pub name: String,
    /// The program that runs it, as the file writes it.
    pub cli: String,
    /// Its model, as its program names it.
    pub model: String,
    /// How much it thinks, as the file writes it.
    pub effort: String,
    /// Whether each task has a new conversation. Else a task keeps its conversation.
    pub stateless: bool,
}

/// A name for an expression, which the guards and the prompts use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowLet {
    /// The name.
    pub name: String,
    /// Its CEL expression.
    pub expression: String,
}
