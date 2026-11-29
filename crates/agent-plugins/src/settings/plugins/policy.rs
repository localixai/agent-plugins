//! Ported from `src/settings/plugins/policy.ts` at sha256:8e2cab67ce74, held to its vectors.
//!
//! The plugin keys of the settings as one object over a view (docs/API.md, "Settings").

use std::sync::Arc;

use super::enabled_plugins::{EnabledDecision, enabled_plugin, force_enabled_by_managed};
use super::mod_order::{ModOrderContext, ModOrderResult, mod_order};
use super::plugin_config::{PluginConfig, plugin_config};
use super::suggestions::suggestion_marketplaces;
use super::sync_plugins::{SyncDecision, sync_decision};
use super::trust_warning::{STANDARD_TRUST_WARNING, trust_warning};
use crate::js::JsValue;
use crate::settings::view::PolicyView;

/// The plugin keys of the settings as one object over a view.
pub struct PluginSettingsPolicy {
    view: Arc<dyn PolicyView>,
    context: ModOrderContext,
}

/// The policy over `view`.
#[must_use]
pub fn create_plugin_settings_policy(
    view: Arc<dyn PolicyView>,
    context: ModOrderContext,
) -> PluginSettingsPolicy {
    PluginSettingsPolicy { view, context }
}

impl PluginSettingsPolicy {
    /// Whether the plugin `id` is enabled, and which file decided.
    pub fn enabled(&self, id: &str, manifest_default_enabled: Option<bool>) -> EnabledDecision {
        enabled_plugin(&*self.view, id, manifest_default_enabled.unwrap_or(true))
    }

    /// Whether managed settings force-enable the plugin `id`.
    pub fn force_enabled_by_managed(&self, id: &str) -> bool {
        force_enabled_by_managed(&*self.view, id)
    }

    /// The plugin's saved configuration.
    pub fn config(&self, id: &str) -> PluginConfig {
        plugin_config(&*self.view, id)
    }

    /// The order the mods load in.
    pub fn mod_order(&self, org_mods: &[String]) -> ModOrderResult {
        mod_order(&*self.view, &self.context, org_mods)
    }

    /// Whether the claude.ai plugins sync.
    pub fn sync_claude_ai_plugins(&self) -> SyncDecision {
        sync_decision(&*self.view)
    }

    /// The trust warning shown before an install; `standard` defaults to the standard one.
    pub fn trust_warning(&self, standard: Option<&str>) -> String {
        trust_warning(&*self.view, standard.unwrap_or(STANDARD_TRUST_WARNING))
    }

    /// The marketplaces whose plugins may be suggested.
    pub fn suggestion_marketplaces(&self, registered: &JsValue) -> Vec<String> {
        suggestion_marketplaces(&*self.view, registered)
    }
}
