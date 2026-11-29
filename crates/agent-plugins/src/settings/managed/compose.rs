//! Ported from `src/settings/managed/compose.ts` at sha256:67c1b8763e97, held to its vectors.
//!
//! Which managed sources apply and the managed tier they make (managed-settings.md, "How Claude Code
//! combines managed sources", "Keys read from every admin source", "Compose every managed source";
//! settings-reference.md, `managedSourcesBehavior`). Pure over the documents the host read.

use serde::{Deserialize, Serialize};

use crate::format::issues::PluginIssue;
use crate::js::JsValue;
use crate::settings::layers::PolicyLayer;
use crate::settings::managed::admin_source::{
    AdminDocument, ManagedSource, unreadable_verdict, verdict_issue,
};
use crate::settings::managed::cross_source::{InForceNote, not_in_force};
use crate::settings::managed::login_keys::{MachineKeys, managed_layer, with_sign_in_requirement};
use crate::settings::managed::policy_helper::{HelperKey, PolicyHelper, read_policy_helper};

mod documents;
pub(crate) use documents::without;
use documents::{
    behavior_of, by_rank, is_admin, is_remote, label_of, member, policy_of, without_control_keys,
};

/// `managedSourcesBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ManagedBehavior {
    /// The highest source that delivers a policy is the policy.
    FirstWins,
    /// Every source that delivers one, combined.
    Merge,
}

/// The behaviors.
pub const MANAGED_BEHAVIORS: [ManagedBehavior; 2] =
    [ManagedBehavior::FirstWins, ManagedBehavior::Merge];

/// How the composition is asked for.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeOptions {
    /// The host passed parent settings that carry a restrictive key. HKCU "applies only when no admin
    /// document is present above it and no host-supplied parent settings supply a restrictive key".
    #[serde(default)]
    pub parent_restrictive: Option<bool>,
}

/// What the policy helper does on this machine.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperPlan {
    /// The helper the highest source that carries a policy key names; absent when none, or its value is invalid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub helper: Option<PolicyHelper>,
    /// The helper runs at launch: its source is an MDM policy or a managed file.
    pub runs_at_launch: bool,
    /// Server-managed settings are the policy, so the helper waits for a fetch that reports them removed.
    pub shadowed_by_remote: bool,
}

/// The managed tier and what made it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "it mirrors the interface of the package, whose members are independent facts"
)]
pub struct ManagedComposition {
    /// The managed tier: the layer to give the policy view.
    pub layer: PolicyLayer,
    /// The behavior read.
    pub behavior: ManagedBehavior,
    /// The sources applied, highest first.
    pub used: Vec<ManagedSource>,
    /// Sources found and not applied.
    pub skipped: Vec<ManagedSource>,
    /// `/status` `Setting sources`: `Enterprise managed settings (file)`; absent when no source delivers a policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setting_sources: Option<String>,
    /// `/status` `Skipped sources`; absent when none was skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_sources: Option<String>,
    /// An administrator deploys managed settings here (`PolicyContext.hasManagedSettings`).
    pub has_managed_settings: bool,
    /// `parentSettingsBehavior` is `"merge"` in the highest-priority admin source (`PolicyContext.parentMerge`).
    pub parent_merge: bool,
    /// The repaired settings of every admin source that delivers a policy key, highest first.
    pub admins: Vec<JsValue>,
    /// Some admin source sets `forceRemoteSettingsRefresh` to `true`. "The startup check runs before the
    /// helper and reads any admin source", so a helper's output does not change it.
    pub force_remote_refresh: bool,
    /// What the policy helper does.
    pub helper: HelperPlan,
    /// A lock or allowlist an admin source sets and another overrides.
    pub not_in_force: Vec<InForceNote>,
    /// What reading and composing reported.
    pub issues: Vec<PluginIssue>,
    /// A present admin document cannot be parsed, or one cannot be read and no source supplies a policy: Claude Code exits.
    pub fatal: bool,
}

/// `/status` when no source applies and "an embedding host supplied restrictive settings".
const PARENT_PROCESS_LINE: &str = "Enterprise managed settings (parent process)";

/// `Enterprise managed settings (remote + file, merged)`.
fn setting_sources_line(used: &[&AdminDocument], merging: bool) -> Option<String> {
    if used.is_empty() {
        return None;
    }
    let merged = if merging && used.len() > 1 {
        ", merged"
    } else {
        ""
    };
    let labels: Vec<String> = used.iter().map(|document| label_of(document)).collect();
    Some(format!(
        "Enterprise managed settings ({}{merged})",
        labels.join(" + ")
    ))
}

fn helper_plan_of(delivering: &[&AdminDocument]) -> (HelperPlan, Vec<PluginIssue>) {
    let top = delivering.first();
    let machine_top = delivering.iter().find(|document| !is_remote(document));
    let value = machine_top
        .map(|document| member(&document.settings, "policyHelper"))
        .unwrap_or_default();
    let (Some(top), false) = (top, value.is_undefined()) else {
        return (HelperPlan::default(), Vec::new());
    };
    match read_policy_helper(&value) {
        HelperKey::Issue { issue } => (HelperPlan::default(), vec![issue]),
        HelperKey::Helper { helper } => {
            let shadowed_by_remote = is_remote(top);
            let plan = HelperPlan {
                helper: Some(helper),
                runs_at_launch: !shadowed_by_remote,
                shadowed_by_remote,
            };
            (plan, Vec::new())
        }
    }
}

/// An unreadable admin source with no policy to fall back on: the issues, and whether it exits.
fn unreadable_issues(admins: &[&AdminDocument]) -> (Vec<PluginIssue>, bool) {
    let verdicts: Vec<_> = admins
        .iter()
        .filter_map(|document| {
            let (cause, at) = (document.unreadable?, document.unreadable_at.as_ref()?);
            Some(unreadable_verdict(cause, &at.label, &at.reason))
        })
        .collect();
    let issues = verdicts
        .iter()
        .map(|verdict| verdict_issue(verdict, "managed:"))
        .collect();
    (issues, verdicts.iter().any(|verdict| verdict.exits))
}

/// Which documents apply: the admin sources that deliver a policy, or the user-writable fallback.
struct Selection<'a> {
    admins: Vec<&'a AdminDocument>,
    delivering: Vec<&'a AdminDocument>,
    behavior: ManagedBehavior,
    /// Some admin document is present, so the HKCU registry is never applied beneath it.
    any_admin: bool,
    /// The HKCU documents that deliver a policy key, applied or not.
    hkcu: Vec<&'a AdminDocument>,
    used: Vec<&'a AdminDocument>,
}

fn select<'a>(ranked: &'a [AdminDocument], options: ComposeOptions) -> Selection<'a> {
    let admins: Vec<&AdminDocument> = ranked
        .iter()
        .filter(|document| is_admin(document) && !document.broken)
        .collect();
    let delivering: Vec<&AdminDocument> = admins
        .iter()
        .copied()
        .filter(|document| document.delivers)
        .collect();
    let behavior = behavior_of(&admins);
    let any_admin = ranked
        .iter()
        .any(|document| is_admin(document) && document.present);
    let hkcu: Vec<&AdminDocument> = ranked
        .iter()
        .filter(|document| !is_admin(document) && document.delivers)
        .collect();
    let fallback = if !any_admin && options.parent_restrictive != Some(true) {
        hkcu.clone()
    } else {
        Vec::new()
    };
    let applied = if behavior == ManagedBehavior::Merge {
        delivering.clone()
    } else {
        delivering.iter().copied().take(1).collect()
    };
    let used = if delivering.is_empty() {
        fallback
    } else {
        applied
    };
    Selection {
        admins,
        delivering,
        behavior,
        any_admin,
        hkcu,
        used,
    }
}

/// The settings of the selection; an invalid `policyHelper` is a dropped entry, so the session starts on the rest.
fn settings_of(selection: &Selection<'_>, helper_issues: &[PluginIssue]) -> JsValue {
    let chosen = if selection.delivering.is_empty() {
        let first = selection
            .used
            .first()
            .map(|document| document.settings.clone())
            .unwrap_or_default();
        with_sign_in_requirement(&without_control_keys(&first), &JsValue::Undefined)
    } else {
        policy_of(&selection.delivering, selection.behavior)
    };
    if helper_issues.is_empty() {
        chosen
    } else {
        without(&chosen, |name| name == "policyHelper")
    }
}

/// The managed tier of the documents the host read.
#[must_use]
pub fn compose_managed(
    documents: Vec<AdminDocument>,
    options: ComposeOptions,
) -> ManagedComposition {
    let ranked = by_rank(documents);
    let selection = select(&ranked, options);
    let (helper, helper_issues) = helper_plan_of(&selection.delivering);
    let settings = settings_of(&selection, &helper_issues);
    let (unreadable, exits) = if selection.delivering.is_empty() {
        unreadable_issues(&selection.admins)
    } else {
        (Vec::new(), false)
    };
    let is_used = |document: &&AdminDocument| {
        selection
            .used
            .iter()
            .any(|used| std::ptr::eq(*used, *document))
    };
    let skipped: Vec<&AdminDocument> = selection
        .delivering
        .iter()
        .chain(&selection.hkcu)
        .copied()
        .filter(|document| !is_used(document))
        .collect();
    let admin_settings: Vec<JsValue> = selection
        .delivering
        .iter()
        .map(|document| document.settings.clone())
        .collect();
    let merging = selection.behavior == ManagedBehavior::Merge;
    let machine = selection
        .delivering
        .iter()
        .find(|document| !is_remote(document));
    let first = admin_settings.first().cloned().unwrap_or_default();
    let mut issues: Vec<PluginIssue> = ranked
        .iter()
        .flat_map(|document| document.issues.iter().cloned())
        .collect();
    issues.extend(helper_issues);
    issues.extend(unreadable);
    ManagedComposition {
        layer: managed_layer(
            settings.clone(),
            machine
                .map(|document| MachineKeys {
                    invalid: document.invalid.clone(),
                })
                .as_ref(),
        ),
        behavior: selection.behavior,
        used: selection
            .used
            .iter()
            .map(|document| document.source)
            .collect(),
        skipped: skipped.iter().map(|document| document.source).collect(),
        setting_sources: setting_sources_line(
            &selection.used,
            merging && !selection.delivering.is_empty(),
        )
        .or_else(|| {
            (options.parent_restrictive == Some(true)).then(|| PARENT_PROCESS_LINE.to_owned())
        }),
        skipped_sources: (!skipped.is_empty()).then(|| {
            skipped
                .iter()
                .map(|document| label_of(document))
                .collect::<Vec<_>>()
                .join(", ")
        }),
        has_managed_settings: selection.any_admin,
        parent_merge: member(&first, "parentSettingsBehavior") == JsValue::from("merge"),
        force_remote_refresh: admin_settings
            .iter()
            .any(|doc| member(doc, "forceRemoteSettingsRefresh") == JsValue::Bool(true)),
        helper,
        not_in_force: not_in_force(&admin_settings, &settings),
        admins: admin_settings,
        issues,
        fatal: ranked
            .iter()
            .any(|document| document.broken && is_admin(document))
            || exits,
    }
}

crate::registry::exports! {
    "settings/managed/compose" {
        "MANAGED_BEHAVIORS" => ok || MANAGED_BEHAVIORS;
        "composeManaged" => ok |documents: Vec<AdminDocument>, options: Option<ComposeOptions>|
            compose_managed(documents, options.unwrap_or_default());
    }
}
