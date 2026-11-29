//! Ported from `src/settings/hooks/custom-commands.ts` at sha256:a41a4b27a1e0, held to its vectors.
//!
//! The commands that follow the hooks (settings-reference.md, `disableAllHooks` "Status line and
//! file suggestion gates" and `allowManagedHooksOnly`; goal.md, "Requirements"): the status line,
//! the file suggestion command, plugin monitors and `/goal`. The kit
//! gives the decision; rendering, starting a monitor and running a command stay the host's.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::hook_gate::HookGate;
use super::origins::ForceEnabled;

/// "Off entirely" per command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandsDisabled {
    /// The status line.
    pub status_line: bool,
    /// The file suggestion command.
    pub file_suggestion: bool,
}

/// The decisions about the commands that follow the hooks.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandGates {
    /// "Off entirely": managed settings set `disableAllHooks`, or the folder is not trusted under
    /// the workspace trust rule of hooks in settings files. Checked before the narrowing.
    pub commands_disabled: CommandsDisabled,
    /// "Narrowed to managed settings": `allowManagedHooksOnly`, a `disableAllHooks` that is `true`
    /// outside managed settings after precedence, or `--safe-mode`. A managed value runs; any
    /// other is skipped without a warning.
    pub command_settings_narrowed_to_managed: bool,
    /// The gate `monitors_run` asks.
    #[serde(skip)]
    pub gate: Arc<HookGate>,
    /// `/goal` "depends on hooks": not while hooks are disabled, restricted to managed ones, or
    /// untrusted.
    pub goal_command_available: bool,
}

/// The facts about the session the host knows and the settings do not.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandSessionFacts {
    /// The folder is trusted. Defaults to `true`.
    #[serde(default)]
    pub folder_trusted: Option<bool>,
    /// Claude Code was started with `--safe-mode`. Defaults to `false`.
    #[serde(default)]
    pub safe_mode: Option<bool>,
}

impl CommandGates {
    /// A plugin's monitors do not start under `allowManagedHooksOnly` unless managed settings
    /// force-enable the plugin, matched on the whole `plugin@marketplace` id.
    pub fn monitors_run(&self, plugin: &str) -> bool {
        !self.gate.managed_only || self.gate.force_enabled(plugin)
    }
}

/// The decisions about the commands that follow the hooks.
#[must_use]
pub fn create_command_gates(gate: &Arc<HookGate>, session: CommandSessionFacts) -> CommandGates {
    let trusted = session.folder_trusted.unwrap_or(true);
    let off = gate.managed_disable || !trusted;
    CommandGates {
        commands_disabled: CommandsDisabled {
            status_line: off,
            file_suggestion: off,
        },
        command_settings_narrowed_to_managed: gate.managed_only
            || gate.other_disable
            || session.safe_mode.unwrap_or(false),
        goal_command_available: trusted
            && !gate.managed_only
            && !gate.managed_disable
            && !gate.other_disable,
        gate: Arc::clone(gate),
    }
}
