//! Ported from `src/loading/plugin-model.ts` at sha256:28c0a4459c8b, held to its vectors.
//! The plugin a load gives, and the load's result.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::readers_assets::{PluginTheme, PluginWorkflow};
use super::readers_text::PluginTextFile;
use crate::format::hooks_settings::HooksSettings;
use crate::format::issues::PluginIssue;
use crate::format::lsp_config::LspServer;
use crate::format::mcp_config::McpBundleConfig;
use crate::format::monitors::Monitor;
use crate::format::plugin_notes::PluginNote;
use crate::js::{JsObject, JsValue};

/// A plugin that loaded (`Plugin`), its members in the order the TypeScript writes them.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plugin {
    /// The name components are namespaced under.
    pub name: String,
    /// The manifest; `undefined` without one.
    pub manifest: JsValue,
    /// The skill files.
    pub skills: Vec<PluginTextFile>,
    /// The command files.
    pub commands: Vec<PluginTextFile>,
    /// The agent files.
    pub agents: Vec<PluginTextFile>,
    /// The hooks.
    pub hooks: HooksSettings,
    /// The MCP servers, by name.
    pub mcp_servers: JsObject,
    /// The LSP servers, by name.
    pub lsp_servers: IndexMap<String, LspServer>,
    /// The output style files.
    pub output_styles: Vec<PluginTextFile>,
    /// The workflows.
    pub workflows: Vec<PluginWorkflow>,
    /// The themes.
    pub themes: Vec<PluginTheme>,
    /// The monitors.
    pub monitors: Vec<Monitor>,
    /// The files directly in `bin/`.
    pub bin: Vec<String>,
    /// The plugin's `settings.json`.
    pub settings: JsObject,
    /// The bundled servers' own settings, by name.
    pub mcp_bundles: IndexMap<String, McpBundleConfig>,
    /// The manifest's `userConfig`, or none.
    pub user_config: JsValue,
    /// Whether the plugin has `bin/`.
    pub has_bin: bool,
}

/// What a load gives (`LoadedPlugin`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedPlugin {
    /// The plugin; none when it does not load at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<Plugin>,
    /// What was wrong.
    pub issues: Vec<PluginIssue>,
    /// The debug log's lines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug: Option<Vec<String>>,
    /// What a plugin that loads is noted for in `claude plugin list` and `/plugin` (`notes` and
    /// `noteDetails`, spec §17.8.2): an ignored display field, an `engines` range it is outside of
    /// but loads anyway from a local folder or that is not a range, a deprecated `agent` default.
    /// Absent when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<PluginNote>>,
}
