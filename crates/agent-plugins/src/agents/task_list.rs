//! Ported from `src/agents/task-list.ts` at sha256:cebd942c0284, held to its vectors.
//!
//! What the client's task list (`/tasks`) shows of subagents (§5.8.2 "Checking", §5.12.3): each
//! subagent's row names the model it runs on and its effort level when one is set, and a row
//! reopens the transcripts of subagents that have left the list unless
//! `CLAUDE_CODE_SUBAGENT_HISTORY=0`. Drawing the list is the host's; the kit says what a row
//! carries.

use serde::{Deserialize, Serialize};

use crate::format::env_flag::is_falsy_env;
use crate::js::JsValue;

/// One subagent's row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentTaskRow {
    /// The model the subagent runs on: `resolveSubagentModel`, after `checkAgainstAllowlist`.
    pub model: String,
    /// The effort level set for the subagent (`resolveSubagentEffort`), a level's name or a
    /// number; `undefined` (left out) when none is set.
    #[serde(default, skip_serializing_if = "JsValue::is_undefined")]
    pub effort: JsValue,
}

/// The row of one subagent: its model, and its effort level only when there is one.
#[must_use]
pub fn subagent_task_row(input: SubagentTaskRow) -> SubagentTaskRow {
    input
}

/// Whether the task list offers the row from which the user reopens subagents that have ended:
/// `CLAUDE_CODE_SUBAGENT_HISTORY=0` removes it (any off spelling, as every on/off variable;
/// J3.16).
#[must_use]
pub fn offers_subagent_history(value: Option<&str>) -> bool {
    !is_falsy_env(value)
}

crate::registry::exports! {
    "agents/task-list" {
        "subagentTaskRow" => ok |input: SubagentTaskRow| subagent_task_row(input);
        "offersSubagentHistory" => ok |value: Option<String>| offers_subagent_history(value.as_deref());
    }
}
