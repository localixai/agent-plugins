//! Ported from `src/hooks/output/cowork-answers.ts` at sha256:1d7985233d63, held to its vectors.
//!
//! Agent Plugins Extended §7.5.13 `PostToolUse`, `updatedToolOutput`: "In a Cowork cloud session
//! the client ignores it for `AskUserQuestion` and `ExitPlanMode`, and Claude reads the original
//! answer or plan". Whether the session is one is the host's (`DispatchRequest.coworkCloud`).

use crate::hooks::verdict::types::MergedOutput;
use crate::js::JsValue;

/// The tools whose answer or plan a Cowork cloud session keeps as the user gave it.
const KEPT_IN_COWORK: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

/// The merged effects without a hook's `updatedToolOutput` where the session keeps the original.
#[must_use]
pub fn with_cowork_answers(
    mut merged: MergedOutput,
    cowork_cloud: Option<bool>,
    facts: &JsValue,
) -> MergedOutput {
    if cowork_cloud != Some(true) {
        return merged;
    }
    let tool_name = facts.get("tool_name").and_then(JsValue::as_str);
    if !tool_name.is_some_and(|name| KEPT_IN_COWORK.contains(&name)) {
        return merged;
    }
    if merged
        .effects
        .get("updatedToolOutput")
        .is_none_or(JsValue::is_undefined)
    {
        return merged;
    }
    merged.effects.shift_remove("updatedToolOutput");
    merged
}
