//! Ported from `src/host/session-hooks.ts` at sha256:7f6ef82eff2e, held to its vectors.
//!
//! The hook session of one turn (`sessionOf`): the common input fields and the gates, built from
//! the state and the turn's fields, the force-enabled plugins decided in one call. The turn's hook
//! part over the session's core is `session_hook_scope`.

use serde::Deserialize;

use super::state::HostState;
use crate::hooks::contracts::{DisableAllHooks, HookAgent, HookEffort, HookSession};
use crate::js::Set;
use crate::settings::hooks::origins::ForceEnabled;

/// What the turn gives of its `SessionOptions` (the fields alone: the options hold the host's
/// ports), and whether its MCP port is there.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTurn {
    /// `sessionId`.
    #[serde(default)]
    pub session_id: String,
    /// `transcriptPath`.
    #[serde(default)]
    pub transcript_path: String,
    /// `cwd`.
    #[serde(default)]
    pub cwd: String,
    /// `permissionMode`.
    #[serde(default)]
    pub permission_mode: Option<String>,
    /// `effort`.
    #[serde(default)]
    pub effort: Option<HookEffort>,
    /// `promptId`.
    #[serde(default)]
    pub prompt_id: Option<String>,
    /// `scratchpadDir`.
    #[serde(default)]
    pub scratchpad_dir: Option<String>,
    /// `agent`.
    #[serde(default)]
    pub agent: Option<HookAgent>,
    /// `interactive`; default true.
    #[serde(default)]
    pub interactive: Option<bool>,
    /// `trusted`; default true.
    #[serde(default)]
    pub trusted: Option<bool>,
    /// `folderTrustAccepted`.
    #[serde(default)]
    pub folder_trust_accepted: Option<bool>,
    /// The session's ports hold an MCP caller.
    #[serde(default)]
    pub mcp_available: bool,
}

/// The hook session of one turn: the common input fields and the gates. `promptId`,
/// `scratchpadDir`, `agent` and `folderTrustAccepted` pass through as given; absent, the input
/// omits them.
pub fn session_of(state: &HostState, turn: SessionTurn) -> HookSession {
    let gates = &state.gates;
    let mut force_enabled = Vec::new();
    for plugin in &state.active {
        let id = plugin.id();
        if gates.gate.force_enabled(id) && !force_enabled.iter().any(|known| known == id) {
            force_enabled.push(id.to_owned());
        }
    }
    HookSession {
        session_id: turn.session_id,
        transcript_path: turn.transcript_path,
        cwd: turn.cwd,
        permission_mode: turn.permission_mode,
        effort: turn.effort,
        prompt_id: turn.prompt_id,
        scratchpad_dir: turn.scratchpad_dir,
        agent: turn.agent,
        interactive: turn.interactive.unwrap_or(true),
        trusted: turn.trusted.unwrap_or(true),
        folder_trust_accepted: turn.folder_trust_accepted,
        disable_all_hooks: DisableAllHooks {
            effective: gates.disable_all_hooks.effective,
            managed_locked: gates.disable_all_hooks.managed_locked,
        },
        enabled_plugins: None,
        allow_managed_hooks_only: Some(gates.allow_managed_hooks_only),
        force_enabled_plugins: Some(Set {
            members: force_enabled,
        }),
        plugin_only_hooks: Some(gates.plugin_only_hooks),
        mcp_available: turn.mcp_available,
    }
}
