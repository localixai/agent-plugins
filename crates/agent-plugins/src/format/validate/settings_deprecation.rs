//! Ported from `src/format/validate/settings-deprecation.ts` at sha256:08dbde9b0bfb, held to its vectors.
//!
//! The validator's deprecation warnings for a plugin's defaults (spec §12.6 item 2, Judgment J2.9):
//! `agent` and `subagentStatusLine` in the manifest's `settings` or the root `settings.json`, whatever
//! the value; nothing for any other key, a value of the wrong type or a file that does not parse.
//! `subagentStatusLine`'s text names the key itself, so the kit gives it the path `root`, which names
//! no field (spec/judgments.md).

use super::finding::{Finding, warning_at};
use crate::format::plugin_settings::PLUGIN_AGENT_DEPRECATED;
use crate::js::JsValue;

const STATUS_LINE: &str =
    "subagentStatusLine is deprecated in favor of mods and will stop working in a future release.";

/// `prefix` is `settings.` for the manifest and empty for `settings.json`.
#[must_use]
pub fn settings_deprecations(value: &JsValue, prefix: &str) -> Vec<Finding> {
    let Some(members) = value.as_object() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    if members.contains_key("agent") {
        found.push(warning_at(
            &format!("{prefix}agent"),
            PLUGIN_AGENT_DEPRECATED,
        ));
    }
    if members.contains_key("subagentStatusLine") {
        found.push(warning_at("root", &format!("{prefix}{STATUS_LINE}")));
    }
    found
}

crate::registry::exports! {
    "format/validate/settings-deprecation" {
        "settingsDeprecations" => ok |value: JsValue, prefix: String| settings_deprecations(&value, &prefix);
    }
}
