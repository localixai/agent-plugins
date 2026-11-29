//! Ported from `src/settings/context.ts` at sha256:c965594ac24d, held to its vectors.
//!
//! What a host tells the policy besides the layers: plain data it copies in, so the kit reads no
//! `process.env`, no file and no account. Every field is a fact the docs make a decision depend on
//! and no settings file holds.

use std::fmt;
use std::sync::Arc;

use indexmap::IndexMap;

use crate::settings::channels::allowlist::ChannelPluginRef;
use crate::settings::channels::channel_gate::ChannelAccount;
use crate::settings::layers::PolicyScope;
use crate::settings::marketplaces::registry::OFFICIAL_MARKETPLACE;
use crate::settings::workflows::size::WorkflowSize;

/// An environment as a host copies it in: variable names to their text, or unset.
pub type PolicyEnv = IndexMap<String, Option<String>>;

/// Whether the user accepted the workspace trust dialog for the folder of that kind of settings
/// file: asked of `project`, `local` and `addDir`.
pub type FolderTrust = Arc<dyn Fn(PolicyScope) -> bool + Send + Sync>;

/// The account's plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Pro signed in: workflows are off by default and the size guideline is `small` there
    /// (`enableWorkflows`).
    pub pro: bool,
}

/// What a host tells the policy besides the layers.
#[derive(Clone)]
pub struct PolicyContext {
    /// How the session signs in (settings-reference.md, `channelsEnabled` and `prependPlugins`).
    pub account: ChannelAccount,
    /// The account's plan.
    pub plan: Plan,
    /// An administrator deploys managed settings on this machine, whether or not the host passed
    /// them.
    pub has_managed_settings: bool,
    /// The administrator set `parentSettingsBehavior: "merge"` (claude-apps-gateway.md).
    pub parent_merge: bool,
    /// Whether the user accepted the workspace trust dialog for the folder of that kind of
    /// settings file.
    pub is_folder_trusted: FolderTrust,
    /// Git tracks `.claude/settings.local.json`, or `.claude` is a symlink: the file is then
    /// repository-supplied and its allow rules and directories wait for the trust dialog
    /// (permissions.md, "When your local settings file needs trust"). Defaults to `false`.
    pub local_settings_tracked: Option<bool>,
    /// `.claude/settings.local.json` sits inside a git repository. "In a directory that isn't a git
    /// repository, or when git tracks the file, Claude Code treats `.claude/settings.local.json` as
    /// repository settings" for the read and write blocks (settings-reference.md,
    /// `permissions.blockReadsOutsideWorkingDirectories`). Defaults to `false`, the side that
    /// grants less.
    pub local_settings_in_repository: Option<bool>,
    /// The host's environment: `CLAUDE_CODE_DISABLE_BUNDLED_SKILLS`, `CLAUDE_CODE_DISABLE_WORKFLOWS`
    /// (env-vars.md).
    pub env: PolicyEnv,
    /// Anthropic's default channel allowlist; "the channel plugins in claude-plugins-official"
    /// (channels.md), not listed in the docs.
    pub default_channel_allowlist: Vec<ChannelPluginRef>,
    /// Marketplaces Anthropic runs whose `autoUpdate` defaults on (plugins/loading.md); the docs
    /// name only one.
    pub official_marketplaces: Vec<String>,
    /// The organization turned workflows off on the Claude Code admin settings page (workflows.md).
    pub org_workflows_off: Option<bool>,
    /// Claude Code was started with `--safe-mode`. Defaults to `false`.
    pub safe_mode: Option<bool>,
    /// The Dynamic workflow size choice of `/config`, kept in `~/.claude.json`.
    pub workflow_size_choice: Option<WorkflowSize>,
    /// The session has ultracode on (`/effort ultracode`): the `Large workflow` warning does not
    /// show then.
    pub ultracode: Option<bool>,
}

impl fmt::Debug for PolicyContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PolicyContext")
            .field("account", &self.account)
            .field("plan", &self.plan)
            .field("has_managed_settings", &self.has_managed_settings)
            .field("parent_merge", &self.parent_merge)
            .field("local_settings_tracked", &self.local_settings_tracked)
            .field(
                "local_settings_in_repository",
                &self.local_settings_in_repository,
            )
            .field("env", &self.env)
            .field("default_channel_allowlist", &self.default_channel_allowlist)
            .field("official_marketplaces", &self.official_marketplaces)
            .field("org_workflows_off", &self.org_workflows_off)
            .field("safe_mode", &self.safe_mode)
            .field("workflow_size_choice", &self.workflow_size_choice)
            .field("ultracode", &self.ultracode)
            .finish_non_exhaustive()
    }
}

/// The facts a host knows, each one it leaves out `None` (`Partial<PolicyContext>`).
#[derive(Clone, Default)]
pub struct PolicyFacts {
    /// `account`.
    pub account: Option<ChannelAccount>,
    /// `plan`.
    pub plan: Option<Plan>,
    /// `hasManagedSettings`.
    pub has_managed_settings: Option<bool>,
    /// `parentMerge`.
    pub parent_merge: Option<bool>,
    /// `isFolderTrusted`.
    pub is_folder_trusted: Option<FolderTrust>,
    /// `localSettingsTracked`.
    pub local_settings_tracked: Option<bool>,
    /// `localSettingsInRepository`.
    pub local_settings_in_repository: Option<bool>,
    /// `env`.
    pub env: Option<PolicyEnv>,
    /// `defaultChannelAllowlist`.
    pub default_channel_allowlist: Option<Vec<ChannelPluginRef>>,
    /// `officialMarketplaces`.
    pub official_marketplaces: Option<Vec<String>>,
    /// `orgWorkflowsOff`.
    pub org_workflows_off: Option<bool>,
    /// `safeMode`.
    pub safe_mode: Option<bool>,
    /// `workflowSizeChoice`.
    pub workflow_size_choice: Option<WorkflowSize>,
    /// `ultracode`.
    pub ultracode: Option<bool>,
}

/// A `PolicyContext` from the facts a host knows; every fact it leaves out takes the value that grants
/// the least (spec/judgments.md): an API-key (`console`) account without Pro, no managed settings and no
/// parent merge, no folder trusted, an empty environment, no default channel allowlist, and the one
/// official marketplace the docs name (plugins/loading.md).
#[must_use]
pub fn policy_context(facts: PolicyFacts) -> PolicyContext {
    PolicyContext {
        account: facts.account.unwrap_or(ChannelAccount::Console),
        plan: facts.plan.unwrap_or_default(),
        has_managed_settings: facts.has_managed_settings.unwrap_or(false),
        parent_merge: facts.parent_merge.unwrap_or(false),
        is_folder_trusted: facts
            .is_folder_trusted
            .unwrap_or_else(|| Arc::new(|_| false)),
        local_settings_tracked: facts.local_settings_tracked,
        local_settings_in_repository: facts.local_settings_in_repository,
        env: facts.env.unwrap_or_default(),
        default_channel_allowlist: facts.default_channel_allowlist.unwrap_or_default(),
        official_marketplaces: facts
            .official_marketplaces
            .unwrap_or_else(|| vec![OFFICIAL_MARKETPLACE.to_owned()]),
        org_workflows_off: facts.org_workflows_off,
        safe_mode: facts.safe_mode,
        workflow_size_choice: facts.workflow_size_choice,
        ultracode: facts.ultracode,
    }
}

impl Default for PolicyContext {
    fn default() -> Self {
        policy_context(PolicyFacts::default())
    }
}
