//! Part of the port of `src/cli/flags/types.ts`: the session plan and the requests and sources it
//! names.

use super::Customization;
use crate::format::issues::PluginIssue;
use crate::js::{JsObject, JsValue};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Where a session plugin comes from: `directory`: a folder that is a plugin or holds plugins;
/// `archive`: a `.zip` on disk; `url`: a `.zip` to fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionPluginSource {
    /// A folder.
    Directory,
    /// A `.zip` on disk.
    Archive,
    /// A `.zip` to fetch.
    Url,
}

/// The reserved marketplace name the plugin's id ends with: `<name>@inline`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionPluginOrigin {
    /// `inline`.
    Inline,
}

/// A plugin for this session only: `--plugin-dir` and `--plugin-url` load plugins of the `inline` origin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionPluginRequest {
    /// Where it comes from.
    pub source: SessionPluginSource,
    /// The folder, archive or URL.
    pub location: String,
    /// The reserved marketplace name the plugin's id ends with: `<name>@inline`.
    pub origin: SessionPluginOrigin,
}

/// One entry of `--channels`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionChannel {
    /// The entry as typed.
    pub raw: String,
    /// What the channel verdict reads (`channelVerdict`): a `ChannelEntry`.
    pub entry: JsValue,
    /// A `server:<name>` entry names an MCP server, not a plugin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

/// Where a `--mcp-config` value comes from: a JSON string typed on the command line or a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum McpConfigSource {
    /// A JSON string typed on the command line.
    Inline {
        /// The JSON text.
        text: String,
    },
    /// A file.
    File {
        /// Its path.
        path: String,
    },
}

/// Whether `--restricted` lets cloud sessions be created.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CloudSessions {
    /// Allowed.
    Allowed,
    /// Refused.
    Refused,
}

/// What the flags add up to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the package's record of the flags: independent yes-or-no facts, as the interface has them"
)]
pub struct SessionPlan {
    /// Why startup exits with `1`: each a line on stderr. Empty when the session starts.
    pub refusals: Vec<String>,
    /// The `warnings` member of the plan.
    pub warnings: Vec<PluginIssue>,
    /// The `sessionPlugins` member of the plan.
    pub session_plugins: Vec<SessionPluginRequest>,
    /// The `skipped` member of the plan.
    pub skipped: Vec<Customization>,
    /// Whether the session reads stored login credentials (OAuth tokens, the system keychain).
    pub reads_stored_credentials: bool,
    /// Environment variables the flag sets for the session (`--bare` sets `CLAUDE_CODE_SIMPLE`).
    pub env: IndexMap<String, String>,
    /// The settings scopes that load (`PolicyScope`); absent means every one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setting_scopes: Option<Vec<String>>,
    /// The `--settings` layer (`PolicyLayer`), above the files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag_settings: Option<JsValue>,
    /// The `additionalDirectories` member of the plan.
    pub additional_directories: Vec<String>,
    /// The `agent` member of the plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The `--agents` definitions, parsed: one object keyed by agent name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_agents: Option<JsObject>,
    /// The `subagentPromptAppend` member of the plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagent_prompt_append: Option<String>,
    /// The `forwardSubagentText` member of the plan.
    pub forward_subagent_text: bool,
    /// The `channels` member of the plan.
    pub channels: Vec<SessionChannel>,
    /// The `mcpConfigs` member of the plan.
    pub mcp_configs: Vec<McpConfigSource>,
    /// The `strictMcpConfig` member of the plan.
    pub strict_mcp_config: bool,
    /// `-p` with `--mcp-config` waits for pending servers up to this many milliseconds before the first turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_wait_ms: Option<f64>,
    /// The `--mcp-config` servers, by name, the first turn does not wait for: they connect on first use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_wait_skips: Option<Vec<String>>,
    /// The `PermissionMode` of `--permission-mode`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_mode: Option<String>,
    /// The `--tools` list: `[]` disables every built-in tool, `['default']` is the default set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// `--tools` names a task-tracking tool: the session is opted in.
    pub opts_into_task_tools: bool,
    /// The `restricted` member of the plan.
    pub restricted: bool,
    /// `--restricted` confines the built-in file tools to the working directories.
    pub file_tools_confined: bool,
    /// `--restricted` refuses to create cloud sessions.
    pub cloud_sessions: CloudSessions,
    /// What `--add-dir` directories load beyond file access (`flags/add-dir.ts`).
    pub add_dir_loads: Vec<String>,
}
