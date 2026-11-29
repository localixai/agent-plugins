//! Ported from `src/host/session-skill-permission.ts` at sha256:25cd4cd58317, held to its vectors.
//!
//! The default answer for a skill's command when the host gives no `shellPermission`: a
//! `ShellPermission` (`skills::shell_run`) over the session's `DecideContext`.
//!
//! Where the crate answers differently: `decide` failing (a fault of a rule's matcher) threw
//! through the TypeScript function; `ShellPermission` answers a behavior, so such a command is
//! answered `deny` and does not run.

use serde::Deserialize;

use crate::js::JsValue;
use crate::ports::BoxFuture;
use crate::rules::decide::context::DecideContext;
use crate::rules::decide::decide::decide;
use crate::rules::parse::{RuleOrigin, parse_rule};
use crate::rules::types::{Decision, PermissionBehavior, PreparedCall, RuleSource};
use crate::skills::shell_run::{ShellCall, ShellPermission};

/// `decide` has a classifier answer the kit cannot give: auto mode treats it as an ask (it
/// defers).
const fn behavior_of(decision: Decision) -> PermissionBehavior {
    match decision {
        Decision::Allow { .. } => PermissionBehavior::Allow,
        Decision::Ask { .. } | Decision::Classify { .. } => PermissionBehavior::Ask,
        Decision::Deny { .. } => PermissionBehavior::Deny,
    }
}

/// The session's rules, with a command's grants added as allow rules (`rulesPermission`).
pub struct RulesPermission {
    context: DecideContext,
}

impl RulesPermission {
    fn answer_call(&self, call: &ShellCall) -> PermissionBehavior {
        let origin = RuleOrigin {
            behavior: PermissionBehavior::Allow,
            source: RuleSource::Session,
        };
        let grants = call
            .grants
            .iter()
            .filter_map(|text| parse_rule(text, &origin).rule);
        let mut context = self.context.clone();
        context.rules.extend(grants);
        let mut input = crate::js::JsObject::new();
        input.insert("command".to_owned(), JsValue::String(call.command.clone()));
        let mut prepared = crate::js::JsObject::new();
        prepared.insert("toolName".to_owned(), JsValue::String(call.tool.clone()));
        prepared.insert("input".to_owned(), JsValue::Object(input));
        let Ok(prepared) = PreparedCall::deserialize(JsValue::Object(prepared)) else {
            return PermissionBehavior::Deny;
        };
        decide(&prepared, &context).map_or(PermissionBehavior::Deny, behavior_of)
    }
}

impl ShellPermission for RulesPermission {
    fn answer<'a>(&'a self, call: &'a ShellCall) -> BoxFuture<'a, PermissionBehavior> {
        Box::pin(std::future::ready(self.answer_call(call)))
    }
}

/// The default answer for a skill's command (skills.md, "Permission checks on injected
/// commands"): `decide` over the session's rules with the skill's `allowed-tools` added as allow
/// rules, so "Deny and ask rules still override `allowed-tools`". A grant that does not parse
/// grants nothing.
#[must_use]
pub const fn rules_permission(context: DecideContext) -> RulesPermission {
    RulesPermission { context }
}
