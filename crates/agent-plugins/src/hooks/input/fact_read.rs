//! Ported from `src/hooks/input/fact-read.ts` at sha256:069efd08544f, held to its vectors.
//!
//! Reads one field of an event's facts, for the rules that depend on one (`source`, `tool_name`,
//! `prompt`, `agent_id`). Only the facts' own fields count, never one inherited through the
//! prototype.

use crate::js::JsValue;

/// The fact `key`, `undefined` when the facts do not have it.
#[must_use]
pub fn fact_of(facts: &JsValue, key: &str) -> JsValue {
    facts.get(key).cloned().unwrap_or(JsValue::Undefined)
}

/// A fact that is a string; any other value reads as absent.
#[must_use]
pub fn text_fact_of(facts: &JsValue, key: &str) -> Option<String> {
    facts.get(key).and_then(JsValue::as_str).map(str::to_owned)
}

crate::registry::exports! {
    "hooks/input/fact-read" {
        "factOf" => ok |facts: JsValue, key: String| fact_of(&facts, &key);
        "textFactOf" => ok |facts: JsValue, key: String| text_fact_of(&facts, &key);
    }
}
