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
