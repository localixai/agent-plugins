//! Ported from `src/format/plugin-settings.ts` at sha256:7254b893e806, held to its vectors.
//!
//! A plugin's default settings (spec §12.6): the `settings.json` at the plugin root or the inline
//! `settings` manifest key. A deprecated feature: "Only `agent` takes effect. Every other key MUST be
//! dropped at load", `subagentStatusLine` included since 2.1.323 (Judgment J12.17). The type is the
//! official `Settings` one; applying the value (the lowest settings layer) is the host's.
//!
//! `PluginSettings` (`Pick<Settings, 'agent'>`) is held as the object it
//! is, its keys in the order the file wrote them, as the TypeScript builds it.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::format::issues::{PluginIssue, warning};
use crate::js::{JsObject, JsValue, property_order};
use crate::protocol::is_record::is_record;
use crate::zod::{self, Schema};

/// The deprecation warning a validator gives for a plugin's `agent` default, whatever the value,
/// without failing (spec §12.6 item 2): the text after the `agent:` path. The client's startup and
/// `claude plugin list` warnings use the same text (Judgment J12.14).
pub const PLUGIN_AGENT_DEPRECATED: &str = "A plugin's `agent` setting is deprecated and will stop applying in a future release. Tell people to set `agent` in their own settings or pass --agent.";

static AGENT: LazyLock<Schema> = LazyLock::new(zod::string);

/// One strategy per applied key: the value it keeps, or `undefined` when it is not valid.
fn applied(name: &str) -> Option<fn(&JsValue) -> Option<JsValue>> {
    match name {
        "agent" => Some(|value| AGENT.safe_parse(value).ok()),
        _ => None,
    }
}

/// What reading one settings object gives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginSettingsRead {
    /// Only the keys that take effect and hold a valid value.
    pub settings: JsObject,
    /// What was dropped, and why.
    pub issues: Vec<PluginIssue>,
}

/// True when a read holds a valid `agent`: `settings.json` then wins over the manifest (J12.10).
#[must_use]
pub fn has_applied_settings(read: &PluginSettingsRead) -> bool {
    !read.settings.is_empty()
}

/// Reads one settings object. Judgment (spec/judgments.md): a dropped key and an invalid value for an
/// applied key are warnings (the spec says "dropped" and names no message), and a value that is not
/// an object is a warning naming `origin`: a plugin's defaults never fail the plugin (spec §12.6 item
/// 1, J12.10).
#[must_use]
pub fn read_plugin_settings(raw: &JsValue, origin: &str) -> PluginSettingsRead {
    let Some(members) = raw.as_object().filter(|_| is_record(raw)) else {
        return PluginSettingsRead {
            settings: JsObject::new(),
            issues: vec![warning(
                origin,
                &format!("{origin} must be a JSON object of settings"),
            )],
        };
    };
    let mut issues: Vec<PluginIssue> = Vec::new();
    let mut kept = JsObject::new();
    for (name, value) in property_order(members) {
        let Some(apply) = applied(name) else {
            issues.push(warning(
                &format!("{origin}.{name}"),
                &format!(
                    "Setting \"{name}\" in {origin} is dropped: only \"agent\" takes effect from a plugin"
                ),
            ));
            continue;
        };
        match apply(value) {
            None | Some(JsValue::Undefined) => issues.push(warning(
                &format!("{origin}.{name}"),
                &format!("Setting \"{name}\" in {origin} is dropped: invalid value"),
            )),
            Some(accepted) => {
                kept.insert(name.clone(), accepted);
            }
        }
    }
    PluginSettingsRead {
        settings: kept,
        issues,
    }
}

crate::registry::exports! {
    "format/plugin-settings" {
        "PLUGIN_AGENT_DEPRECATED" => ok || PLUGIN_AGENT_DEPRECATED;
        "hasAppliedSettings" => ok |read: PluginSettingsRead| has_applied_settings(&read);
        "readPluginSettings" => ok |raw: JsValue, origin: String| read_plugin_settings(&raw, &origin);
    }
}
