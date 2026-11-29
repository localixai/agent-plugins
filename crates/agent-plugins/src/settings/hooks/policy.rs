//! Ported from `src/settings/hooks/policy.ts` at sha256:3f8ef7050b5f, held to its vectors.
//!
//! The keys that decide which hooks run, as one object over a view (docs/API.md, "Settings"): the
//! hooks engine asks `runs(origin)` before it runs any hook and `httpHook(url, allowedEnvVars)`
//! before it sends an HTTP request. The same decision as `hookSessionGates`, in the shape of
//! questions.

use std::sync::Arc;

use serde::Deserialize;

use super::custom_commands::{CommandGates, CommandSessionFacts, create_command_gates};
use super::hook_gate::HookGate;
use super::http_policy::{HttpHookOrigin, HttpHookUrlPolicy, HttpHookVerdict};
use super::origins::{HookVerdict, PolicyHookSource};
use super::session_gates::hook_decision;
use crate::settings::managed::parent::{ParentSettingsContext, effective_view};
use crate::settings::view::PolicyView;

/// What the host tells the hook policy besides the layers.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookPolicyContext {
    /// The parent-settings facts.
    #[serde(flatten)]
    pub parent: ParentSettingsContext,
    /// The session facts.
    #[serde(flatten)]
    pub facts: CommandSessionFacts,
}

/// The hook policy: the command gates, and the two questions the hooks engine asks.
#[derive(Debug)]
pub struct HookPolicy {
    /// The commands that follow the hooks.
    pub commands: CommandGates,
    /// The gate `runs` asks.
    pub gate: Arc<HookGate>,
    /// The HTTP hook allowlists `http_hook` asks.
    pub http: HttpHookUrlPolicy,
}

impl HookPolicy {
    /// Whether a hook of an origin runs.
    pub fn runs(&self, origin: &PolicyHookSource) -> HookVerdict {
        self.gate.runs(origin)
    }

    /// Whether an HTTP hook may send its request.
    #[must_use]
    pub fn http_hook(
        &self,
        url: &str,
        hook_allowed_env_vars: &[String],
        hook: Option<HttpHookOrigin>,
    ) -> HttpHookVerdict {
        self.http.check(url, hook_allowed_env_vars, hook)
    }
}

/// The hook policy over a view the parent rules were already applied to (`resolvePolicy`).
pub fn hook_policy_over(effective: Arc<dyn PolicyView>, facts: CommandSessionFacts) -> HookPolicy {
    let decision = hook_decision(effective);
    HookPolicy {
        commands: create_command_gates(&decision.gate, facts),
        gate: decision.gate,
        http: decision.http,
    }
}

/// The hook policy over `view` under the parent-settings rules.
pub fn create_hook_policy(view: Arc<dyn PolicyView>, context: &HookPolicyContext) -> HookPolicy {
    hook_policy_over(effective_view(view, &context.parent), context.facts)
}
