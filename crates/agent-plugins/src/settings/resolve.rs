//! Ported from `src/settings/resolve.ts` at sha256:3bd66a0e8da8, held to its vectors.
//!
//! Every area of the settings policy over one set of layers, built in one call: the view is the
//! core's (`create_policy_view`), every area reads it, and the host's `PolicyContext` gives each
//! area the facts it reads. The areas that read the context when a method runs (MCP, the
//! marketplace registry) keep it, as the TypeScript's closures kept the object.

use std::sync::Arc;

use crate::format::issues::PluginIssue;
use crate::js::JsValue;
use crate::settings::channels::allowlist::ChannelAllowlistContext;
use crate::settings::channels::channel_gate::ChannelAccount;
use crate::settings::channels::policy::{ChannelSettingsPolicy, create_channel_settings_policy};
use crate::settings::context::PolicyContext;
use crate::settings::customization::policy::{CustomizationPolicy, customization_over};
use crate::settings::hooks::custom_commands::CommandSessionFacts;
use crate::settings::hooks::policy::{HookPolicy, hook_policy_over};
use crate::settings::layers::PolicyScope;
use crate::settings::managed::parent::{ParentSettingsContext, apply_parent_rules, view_over};
use crate::settings::marketplaces::command_sources::{
    CommandSourcePolicy, create_command_source_policy,
};
use crate::settings::marketplaces::gate::{MarketplaceGate, create_marketplace_gate};
use crate::settings::marketplaces::registry::{
    MarketplaceRegistry, RegistryContext, create_marketplace_registry,
};
use crate::settings::mcp::policy::{
    McpPolicyExtras, McpSettingsPolicy, create_mcp_settings_policy,
};
use crate::settings::permissions::policy::{PermissionsPolicy, create_permissions_policy};
use crate::settings::plugins::mod_order::ModOrderContext;
use crate::settings::plugins::policy::{PluginSettingsPolicy, create_plugin_settings_policy};
use crate::settings::skills::policy::{
    SkillPolicyContext, SkillSettingsPolicy, create_skill_settings_policy,
};
use crate::settings::view::{LayersView, PolicyView, create_policy_view};
use crate::settings::workflows::enablement::{WorkflowsContext, WorkflowsPlan};
use crate::settings::workflows::policy::{
    WorkflowPolicyContext, WorkflowSettingsPolicy, create_workflow_settings_policy,
};
use crate::settings::workflows::size::{WorkflowSizeContext, WorkflowSizePlan};

/// The marketplace keys behind one object: the two lists, the registry plan and the command sources.
pub struct MarketplaceSettingsPolicy {
    /// The two lists.
    pub gate: MarketplaceGate,
    /// The registry plan.
    pub registry: MarketplaceRegistry,
    /// The command sources.
    pub command_sources: CommandSourcePolicy,
}

/// Every area of the policy.
pub struct ResolvedPolicy {
    /// The layers as one view, for a key this policy has no area for.
    pub view: Arc<LayersView>,
    /// The plugin keys.
    pub plugins: PluginSettingsPolicy,
    /// The marketplace keys.
    pub marketplaces: MarketplaceSettingsPolicy,
    /// The hook keys.
    pub hooks: HookPolicy,
    /// The skill keys.
    pub skills: SkillSettingsPolicy,
    /// The workflow keys.
    pub workflows: WorkflowSettingsPolicy,
    /// The channel keys.
    pub channels: ChannelSettingsPolicy,
    /// `strictPluginOnlyCustomization`.
    pub customization: CustomizationPolicy,
    /// The MCP keys.
    pub mcp: McpSettingsPolicy,
    /// The permission keys.
    pub permissions: PermissionsPolicy,
    /// What reading the files said, then what the marketplace registry refused.
    pub issues: Vec<PluginIssue>,
}

/// The managed tier the kit composed, as far as the policy reads it (`ManagedComposition`).
#[derive(Clone, Copy, Debug)]
pub struct ManagedFacts {
    /// An administrator deploys managed settings.
    pub has_managed_settings: bool,
    /// Parent settings merge.
    pub parent_merge: bool,
}

/// What `resolvePolicy` is given.
#[derive(Debug)]
pub struct ResolveInput {
    /// The layers.
    pub layers: Vec<JsValue>,
    /// The host's `PolicyContext`.
    pub context: PolicyContext,
    /// The issues `readSettingsLayer` returned for those layers, carried through to `issues`.
    pub issues: Option<Vec<PluginIssue>>,
    /// The layers of the device's own managed sources (an MDM plist, an HKLM registry key, a system
    /// `managed-settings.json`): `allowClaudeInChromeWithManagedMcp` is read from these only.
    pub device_managed: Option<Vec<JsValue>>,
    /// The managed tier the kit composed from the machine's managed sources (`composeManaged`):
    /// whether an administrator deploys managed settings and whether parent settings merge come
    /// from it, not from `context`.
    pub managed: Option<ManagedFacts>,
}

fn marketplaces_of(
    view: &Arc<dyn PolicyView>,
    context: &PolicyContext,
) -> MarketplaceSettingsPolicy {
    let gate = create_marketplace_gate(&**view);
    MarketplaceSettingsPolicy {
        registry: create_marketplace_registry(
            Arc::clone(view),
            RegistryContext {
                is_folder_trusted: Arc::clone(&context.is_folder_trusted),
                official_marketplaces: context.official_marketplaces.clone(),
                check: RegistryContext::check_of(gate.clone()),
            },
        ),
        gate,
        command_sources: create_command_source_policy(&**view),
    }
}

/// The parent rules over the layers: the view every area reads.
fn ruled_view(layers: &[JsValue], parent: &ParentSettingsContext) -> Arc<LayersView> {
    let given = Arc::new(create_policy_view(layers));
    match apply_parent_rules(&*given, parent) {
        None => given,
        Some(kept) => Arc::new(view_over(&kept)),
    }
}

/// The account as `ModOrderContext` names it.
const fn account_name(account: ChannelAccount) -> &'static str {
    match account {
        ChannelAccount::ClaudeaiTeamEnterprise => "claudeaiTeamEnterprise",
        ChannelAccount::ClaudeaiPersonal => "claudeaiPersonal",
        ChannelAccount::Console => "console",
    }
}

fn workflow_context(context: &PolicyContext) -> WorkflowPolicyContext {
    WorkflowPolicyContext {
        workflows: WorkflowsContext {
            env: context.env.clone(),
            plan: WorkflowsPlan {
                pro: context.plan.pro,
            },
            org_workflows_off: context.org_workflows_off,
        },
        size: WorkflowSizeContext {
            plan: WorkflowSizePlan {
                pro: context.plan.pro,
            },
            config_choice: context.workflow_size_choice,
            ultracode: context.ultracode,
        },
    }
}

/// Every area of the settings policy over one set of layers, so a host builds the view once and each
/// area reads its keys through it. The parent settings an embedding host passes are dropped before
/// any area reads them where an administrator deploys managed settings without opting in
/// (judgment: the gateway page words this for hook and skill keys, the marketplace and
/// customization keys follow it). The parent rules are applied once here; every area reads the same
/// `strictPluginOnlyCustomization` through that view, so the hook lock and the customization lock
/// cannot disagree.
pub fn resolve_policy(input: ResolveInput) -> ResolvedPolicy {
    let mut context = input.context;
    if let Some(managed) = input.managed {
        context.has_managed_settings = managed.has_managed_settings;
        context.parent_merge = managed.parent_merge;
    }
    let parent = ParentSettingsContext {
        has_managed_settings: context.has_managed_settings,
        parent_merge: context.parent_merge,
    };
    let ruled = ruled_view(&input.layers, &parent);
    let view: Arc<dyn PolicyView> = Arc::clone(&ruled) as Arc<dyn PolicyView>;
    let customization = customization_over(&*view);
    let marketplaces = marketplaces_of(&view, &context);
    let plugins = create_plugin_settings_policy(
        Arc::clone(&view),
        ModOrderContext {
            has_managed_settings: context.has_managed_settings,
            account: account_name(context.account).to_owned(),
        },
    );
    let hook_facts = CommandSessionFacts {
        folder_trusted: Some((context.is_folder_trusted)(PolicyScope::Project)),
        safe_mode: context.safe_mode,
    };
    let hooks = hook_policy_over(Arc::clone(&view), hook_facts);
    let skill_context = SkillPolicyContext {
        parent,
        env: context.env.clone(),
    };
    let skills = create_skill_settings_policy(Arc::clone(&view), &skill_context);
    let workflows = create_workflow_settings_policy(Arc::clone(&view), workflow_context(&context));
    let channel_context = ChannelAllowlistContext {
        account: context.account,
        has_managed_settings: context.has_managed_settings,
        default_channel_allowlist: context.default_channel_allowlist.clone(),
    };
    let channels = create_channel_settings_policy(&*view, &channel_context);
    let extras = McpPolicyExtras {
        plugin_only_mcp: Some(customization.has("mcp")),
        device_managed: Some(input.device_managed.unwrap_or_default()),
    };
    let permissions = create_permissions_policy(Arc::clone(&view), &context);
    let mcp = create_mcp_settings_policy(Arc::clone(&view), Arc::new(context), extras);
    let refused = marketplaces.registry.registrations();
    let mut issues = input.issues.unwrap_or_default();
    issues.extend(refused.into_iter().flat_map(|each| each.issues));
    ResolvedPolicy {
        view: ruled,
        plugins,
        marketplaces,
        hooks,
        skills,
        workflows,
        channels,
        customization,
        mcp,
        permissions,
        issues,
    }
}
