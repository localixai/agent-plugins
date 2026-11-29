//! Ported from `src/settings/hooks/session-gates.ts` at sha256:37210d9d754a, held to its vectors.
//!
//! What a hook session needs of the settings, as plain data: the one hook decision
//! `createHookPolicy` also gives, in the shape the hook engine's session takes (hooks.md, "Disable
//! or remove hooks", "Hook locations"). Settings is a lower layer than the engine, so the shape is
//! structural, not a type of `hooks`.

use std::sync::Arc;

use serde::Serialize;

use super::hook_gate::{HookGate, HookLocks, create_hook_gate};
use super::http_policy::{
    HttpHookLists, HttpHookOrigin, HttpHookUrlPolicy, create_http_hook_policy, http_hook_lists,
};
use super::origins::ForceEnabled;
use crate::js::JsValue;
use crate::settings::customization::surfaces::read_surface_locks;
use crate::settings::layers::PolicyScope;
use crate::settings::managed::parent::{ParentSettingsContext, effective_view};
use crate::settings::view::PolicyView;

/// `effective`: `disableAllHooks` left after precedence; `managedLocked`: set in managed settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisableAllHooks {
    /// `disableAllHooks` left after precedence.
    pub effective: bool,
    /// Set in managed settings.
    pub managed_locked: bool,
}

/// The `hooks` of one settings file that declares any.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SettingsHooks {
    /// The file's scope.
    pub scope: PolicyScope,
    /// Its `hooks`.
    pub hooks: JsValue,
}

/// What a hook session needs of the settings.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookSessionGates {
    /// `disableAllHooks`.
    pub disable_all_hooks: DisableAllHooks,
    /// `allowManagedHooksOnly`.
    pub allow_managed_hooks_only: bool,
    /// `strictPluginOnlyCustomization` locks the `hooks` surface.
    pub plugin_only_hooks: bool,
    /// The merged HTTP hook allowlists that cover every hook but those of managed settings; a key
    /// no file sets is absent (no limit).
    pub http_policy: HttpHookLists,
    /// The same merged lists for the hooks of managed settings: a key is present only when managed
    /// settings define it (spec §12.7.1, Judgment J12.18).
    pub managed_http_policy: HttpHookLists,
    /// The `hooks` of each settings file that declares any, highest precedence first.
    pub settings_hooks: Vec<SettingsHooks>,
    /// The gate `force_enabled` asks, for the core's own reads (`host/state.rs`).
    #[serde(skip)]
    pub gate: Arc<HookGate>,
}

impl HookSessionGates {
    /// The plugin is force-enabled in managed `enabledPlugins`, which `allowManagedHooksOnly`
    /// exempts.
    pub fn force_enabled(&self, plugin_id: &str) -> bool {
        self.gate.force_enabled(plugin_id)
    }
}

/// The decision about hooks the settings make, read once from a view the parent rules were
/// applied to.
pub struct HookDecision {
    /// The gate.
    pub gate: Arc<HookGate>,
    /// `strictPluginOnlyCustomization` locks the `hooks` surface.
    pub plugin_only_hooks: bool,
    /// The HTTP hook allowlists.
    pub http: HttpHookUrlPolicy,
    /// The view it was read from.
    pub view: Arc<dyn PolicyView>,
}

/// The decision over `effective`.
pub fn hook_decision(effective: Arc<dyn PolicyView>) -> HookDecision {
    let locks = effective.get("strictPluginOnlyCustomization");
    let plugin_only_hooks = read_surface_locks(&locks.unwrap_or_default())
        .locked
        .members
        .contains(&"hooks");
    HookDecision {
        gate: Arc::new(create_hook_gate(
            Arc::clone(&effective),
            HookLocks {
                hooks: plugin_only_hooks,
            },
        )),
        plugin_only_hooks,
        http: create_http_hook_policy(&*effective),
        view: effective,
    }
}

/// The decision as the hook engine's session takes it.
fn session_gates_of(decision: HookDecision) -> HookSessionGates {
    let HookDecision {
        gate,
        plugin_only_hooks,
        view,
        ..
    } = decision;
    let settings_hooks = view
        .each_from_highest("hooks")
        .into_iter()
        .map(|holder| SettingsHooks {
            scope: holder.scope,
            hooks: holder.value,
        })
        .collect();
    HookSessionGates {
        disable_all_hooks: DisableAllHooks {
            effective: gate.managed_disable || gate.other_disable,
            managed_locked: gate.managed_disable,
        },
        allow_managed_hooks_only: gate.managed_only,
        plugin_only_hooks,
        http_policy: http_hook_lists(&*view, HttpHookOrigin::default()),
        managed_http_policy: http_hook_lists(
            &*view,
            HttpHookOrigin {
                managed: Some(true),
            },
        ),
        settings_hooks,
        gate,
    }
}

/// The session facts of the hook gates over these settings, under the parent-settings rules.
pub fn hook_session_gates(
    view: Arc<dyn PolicyView>,
    context: &ParentSettingsContext,
) -> HookSessionGates {
    session_gates_of(hook_decision(effective_view(view, context)))
}
