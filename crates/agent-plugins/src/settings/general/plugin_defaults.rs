//! Ported from `src/settings/general/plugin-defaults.ts` at sha256:86c8c895744e, held to its vectors.
//!
//! A plugin is any object with `name` and `settings`, kept whole (its other members too) where the
//! package keeps it by reference.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::format::plugin_settings::PLUGIN_AGENT_DEPRECATED;
use crate::js::{JsObject, JsValue};
use crate::settings::view::PolicyView;

/// A plugin as its defaults are merged: its name (for the debug line) and its applied settings,
/// with whatever else the host keeps in it.
pub type PluginWithDefaults = JsValue;

/// The settings a plugin applies (`agent`), in the order they were set.
pub type PluginSettings = JsObject;

/// A startup warning: an enabled plugin sets the deprecated `agent` default (spec §12.6 item 2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginDefaultWarning {
    /// The plugin, as the host passed it.
    pub plugin: PluginWithDefaults,
    /// The warning's text.
    pub message: String,
}

/// Spec §12.6, a deprecated feature: last plugin wins, below every settings source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginDefaults {
    /// The merged settings.
    pub settings: PluginSettings,
    /// The plugin each key of `settings` came from: the one loaded last that sets it.
    pub owners: IndexMap<String, PluginWithDefaults>,
    /// The `claude --debug` lines: `Plugin "<b>" overrides setting "<key>" set by plugin "<a>"`.
    pub debug: Vec<String>,
    /// One deprecation warning per plugin that sets `agent`, in load order, whether or not its
    /// value applies; the text is the validator's (Judgment J12.14).
    pub warnings: Vec<PluginDefaultWarning>,
}

const KEYS: [&str; 1] = ["agent"];

/// A plugin's `name`, as a template writes it.
fn name_of(plugin: &PluginWithDefaults) -> String {
    match plugin.get("name") {
        Some(JsValue::String(name)) => name.clone(),
        Some(other) => crate::js::json_stringify(other).unwrap_or_default(),
        None => "undefined".to_owned(),
    }
}

/// The plugins' defaults merged in the order given (the load order): a later plugin's key wins.
#[must_use]
pub fn plugin_defaults_of(plugins: &[PluginWithDefaults]) -> PluginDefaults {
    let mut owners: IndexMap<String, PluginWithDefaults> = IndexMap::new();
    let mut settings = PluginSettings::new();
    let mut debug: Vec<String> = Vec::new();
    for plugin in plugins {
        for key in KEYS {
            let Some(value) = plugin
                .get("settings")
                .and_then(|own| own.get(key))
                .filter(|value| !value.is_undefined())
            else {
                continue;
            };
            if let Some(previous) = owners.get(key) {
                debug.push(format!(
                    "Plugin \"{}\" overrides setting \"{key}\" set by plugin \"{}\"",
                    name_of(plugin),
                    name_of(previous)
                ));
            }
            settings.insert(key.to_owned(), value.clone());
            owners.insert(key.to_owned(), plugin.clone());
        }
    }
    let warnings = plugins
        .iter()
        .filter(|plugin| {
            plugin
                .get("settings")
                .and_then(|own| own.get("agent"))
                .is_some_and(|agent| !agent.is_undefined())
        })
        .map(|plugin| PluginDefaultWarning {
            plugin: plugin.clone(),
            message: PLUGIN_AGENT_DEPRECATED.to_owned(),
        })
        .collect();
    PluginDefaults {
        settings,
        owners,
        debug,
        warnings,
    }
}

/// A key's value after the plugin defaults: from a settings source, or from the plugin named.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SettingWithDefault {
    /// The value.
    pub value: JsValue,
    /// The plugin whose default it is; absent when a settings source sets the key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<PluginWithDefaults>,
}

/// What the settings sources themselves set of the key.
fn own_settings(view: &dyn PolicyView) -> PluginSettings {
    let mut own = PluginSettings::new();
    if let Some(agent) = view.get("agent") {
        own.insert("agent".to_owned(), agent);
    }
    own
}

/// The value of `agent`: "Plugin defaults are the lowest settings layer: an `agent` at any settings
/// level, the user's own in `~/.claude/settings.json` for one, replaces the plugin's" (§12.6 item
/// 4). `undefined` when nothing sets it.
pub fn value_with_plugin_defaults(
    view: &dyn PolicyView,
    key: &str,
    defaults: &PluginDefaults,
) -> Option<SettingWithDefault> {
    if let Some(set) = own_settings(view).get(key) {
        return Some(SettingWithDefault {
            value: set.clone(),
            plugin: None,
        });
    }
    let value = defaults.settings.get(key)?;
    let plugin = defaults.owners.get(key)?;
    Some(SettingWithDefault {
        value: value.clone(),
        plugin: Some(plugin.clone()),
    })
}

crate::registry::exports! {
    "settings/general/plugin-defaults" {
        "pluginDefaultsOf" => ok |plugins: Vec<PluginWithDefaults>| plugin_defaults_of(&plugins);
    }
}
