//! Part of the port of `src/settings/mcp/exclusive.ts`: the scope gates, the exits and the helpers
//! that read a candidate.

use super::{CHROME_BLOCKED_ERROR, MCP_CONFIG_EXIT, McpLoadInput, STRICT_MCP_CONFIG_EXIT};
use crate::js::JsValue;
use crate::settings::mcp::managed_file::ManagedMcpFile;

/// The origin the lists read for a source.
pub(super) fn origin_of(source: &str) -> &str {
    match source {
        "managedFile" | "managedSettings" => source,
        _ => "configured",
    }
}

/// What decides whether a scope's servers load.
#[derive(Clone, Copy)]
pub(super) struct Gate {
    pub(super) exclusive: bool,
    pub(super) plugin_only_mcp: bool,
    pub(super) connectors: bool,
}

pub(super) const fn open(gate: Gate) -> bool {
    !gate.exclusive && !gate.plugin_only_mcp
}

/// Exclusive control "includes plugin-provided servers" in what users cannot use; the connectors Claude
/// Code fetches load unless disabled, and under the file only when `allowAllClaudeAiMcps` allows them;
/// `strictPluginOnlyCustomization` with `mcp` closes `~/.claude.json` and `.mcp.json` (managed-mcp.md,
/// "Choose a pattern").
/// Whether a scope's servers load under a gate.
pub(super) type ScopeGate = fn(Gate) -> bool;

pub(super) const SCOPE_GATES: [(&str, ScopeGate); 5] = [
    ("local", open),
    ("project", open),
    ("user", open),
    ("plugin", |gate| !gate.exclusive),
    ("connector", |gate| gate.connectors),
];

pub(super) type Exit = fn(&McpLoadInput, bool) -> Option<&'static str>;

/// The startup exits, in the order the page lists the cases (`--mcp-config`, then `--strict-mcp-config`,
/// then Chrome); the first that applies is the one. The page does not say which message wins when
/// several apply (spec/judgments.md).
pub(super) const EXITS: [Exit; 3] = [
    |input, exclusive| {
        let flagged = input
            .session
            .mcp_config
            .as_ref()
            .is_some_and(|servers| !servers.is_empty());
        (exclusive && !input.session.cloud && flagged).then_some(MCP_CONFIG_EXIT)
    },
    |input, exclusive| {
        (exclusive && input.session.strict_mcp_config == Some(true))
            .then_some(STRICT_MCP_CONFIG_EXIT)
    },
    |input, exclusive| {
        let flag = input.session.chrome.is_some_and(|chrome| chrome.flag);
        (exclusive && flag && !input.settings.allow_claude_in_chrome_with_managed_mcp)
            .then_some(CHROME_BLOCKED_ERROR)
    },
];

pub(super) fn text<'a>(value: &'a JsValue, key: &str) -> &'a str {
    value.get(key).and_then(JsValue::as_str).unwrap_or_default()
}

/// A managed candidate is the file's when the file defines its name (the module comment says why).
pub(super) fn source_of(candidate: &JsValue, file: Option<&ManagedMcpFile>) -> String {
    let scope = text(candidate, "scope");
    if scope != "managed" {
        return scope.to_owned();
    }
    let in_file = file.is_some_and(|file| file.servers.contains_key(text(candidate, "name")));
    (if in_file {
        "managedFile"
    } else {
        "managedSettings"
    })
    .to_owned()
}

pub(super) fn object(members: Vec<(&str, JsValue)>) -> JsValue {
    JsValue::Object(
        members
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}
