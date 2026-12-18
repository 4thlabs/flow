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
    /// The ways out, in the order they are tried. None in a state that ends the run, or waits.
    pub next: Vec<WorkflowTransition>,
    /// Whether a run waits there for the maintainer, who sends it on, rather than ends.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wait: bool,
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

/// A name for an expression, which the guards and the prompts use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowLet {
    /// The name.
    pub name: String,
    /// Its CEL expression.
    pub expression: String,
}
