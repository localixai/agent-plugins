//! Ported from `src/settings/customization/policy.ts` at sha256:71bf574dad2e, held to its vectors.
//!
//! `strictPluginOnlyCustomization` as one object over a view (docs/API.md, "Settings"): a host's
//! discovery of skills, agents, hooks and MCP servers asks `loads(surface, origin)` per candidate.

use std::collections::HashSet;
use std::sync::Arc;

use super::preapproval::{PreapprovalSkill, allowed_tools_preapproved};
use super::sources::loads;
use super::surfaces::read_surface_locks;
use crate::js::JsValue;
use crate::settings::managed::parent::{ParentSettingsContext, effective_view};
use crate::settings::marketplaces::gate::{
    MarketplaceGate, SkillsDirVerdict, create_marketplace_gate,
};
use crate::settings::view::PolicyView;

/// What `claude mcp add` says while the `mcp` surface is locked: the message errors.md quotes for
/// "Cannot add MCP server when managed settings allow only plugin servers".
const MCP_ADD_REFUSAL: &str = "Cannot add MCP server: your organization's managed settings allow only MCP servers that plugins provide. Install a plugin that provides this server, or ask your administrator to make it available.";

/// The customization policy.
#[derive(Debug)]
pub struct CustomizationPolicy {
    /// The kinds of customization the lock covers.
    pub locked: Vec<String>,
    /// Names in the list that no kind has: they lock nothing, and the status note counts them.
    pub unknown_surface_names: f64,
    /// The marketplace gate `skills_dir_plugins` asks.
    pub gate: MarketplaceGate,
    /// `skills_dir_plugins`'s verdict, for the core's own reads (a session's folder skills).
    pub skills_dir_admitted: bool,
    /// The refusal of `claude mcp add` while MCP servers are locked to plugins; `undefined`
    /// otherwise.
    pub mcp_add_refusal: Option<&'static str>,
}

impl CustomizationPolicy {
    /// Whether the lock covers `surface`.
    #[must_use]
    pub fn has(&self, surface: &str) -> bool {
        self.locked.iter().any(|each| each == surface)
    }

    /// Whether a customization of `surface` from `origin` loads.
    #[must_use]
    pub fn loads(&self, surface: &str, origin: &JsValue) -> bool {
        loads(&self.locked, surface, origin)
    }

    /// Whether skills-directory plugins load, and which key stops them when they do not.
    #[must_use]
    pub fn skills_dir_plugins(&self) -> SkillsDirVerdict {
        self.gate.skills_directory_plugins()
    }

    /// Whether the skill's `allowed-tools` pre-approval holds.
    #[must_use]
    pub fn skill_allowed_tools_preapproved(&self, skill: &PreapprovalSkill) -> bool {
        let locked: HashSet<String> = self.locked.iter().cloned().collect();
        allowed_tools_preapproved(&locked, skill)
    }
}

/// The customization policy over a view the parent rules were already applied to
/// (`resolvePolicy`).
pub fn customization_over(effective: &dyn PolicyView) -> CustomizationPolicy {
    let read = read_surface_locks(
        &effective
            .get("strictPluginOnlyCustomization")
            .unwrap_or_default(),
    );
    let locked: Vec<String> = read
        .locked
        .members
        .iter()
        .map(|&each| each.to_owned())
        .collect();
    let gate = create_marketplace_gate(effective);
    let mcp = locked.iter().any(|each| each == "mcp");
    CustomizationPolicy {
        skills_dir_admitted: gate.skills_directory_plugins().admitted,
        gate,
        mcp_add_refusal: mcp.then_some(MCP_ADD_REFUSAL),
        locked,
        unknown_surface_names: read.unknown_names,
    }
}

/// The key passes the parent filter (claude-apps-gateway.md), but a parent is still ignored where
/// an administrator deploys managed settings and does not let an embedding host add policy.
pub fn create_customization_policy(
    view: Arc<dyn PolicyView>,
    context: &ParentSettingsContext,
) -> CustomizationPolicy {
    customization_over(&*effective_view(view, context))
}
