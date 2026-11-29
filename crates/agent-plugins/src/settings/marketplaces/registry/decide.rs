//! Part of the port of `src/settings/marketplaces/registry.ts`: how a declaration is trusted,
//! decided and named, and the official marketplace's state.

use super::{
    OFFICIAL_MARKETPLACE, PlannedEntry, Registration, RegistrationStatus, RegistryContext,
    SettingsFile,
};
use crate::format::issues::{PluginIssue, error};
use crate::format::marketplace::marketplace_name_lists::is_official_but_off;
use crate::js::{JsValue, property_order};
use crate::settings::layers::{PolicyScope, rank_of};
use crate::settings::marketplaces::headers_helper::planned_source;
use crate::settings::marketplaces::source_validate::registration_problems;
use crate::settings::plugins::enabled_plugins::{DecidedBy, enabled_plugin};
use crate::settings::plugins::plugin_id::parse_plugin_id;
use crate::settings::view::PolicyView;
use indexmap::IndexMap;

/// Whether the file's folder must be trusted first. Project and local files are the documented
/// gate; a `--add-dir` directory's files ask the host too (spec/judgments.md).
pub(super) fn trust(scope: PolicyScope, context: &RegistryContext) -> bool {
    match scope {
        PolicyScope::Managed | PolicyScope::Parent | PolicyScope::Flag | PolicyScope::User => true,
        PolicyScope::Project | PolicyScope::Local | PolicyScope::AddDir => {
            context.is_folder_trusted(scope)
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Declaration {
    pub(super) name: String,
    pub(super) entry: JsValue,
    pub(super) from: PolicyScope,
    /// The layer's position; absent for the official marketplace an `enabledPlugins` entry
    /// implies.
    pub(super) position: Option<usize>,
}

pub(super) fn declarations(view: &dyn PolicyView) -> IndexMap<String, Vec<Declaration>> {
    let mut by_name: IndexMap<String, Vec<Declaration>> = IndexMap::new();
    for holder in view.each_from_highest("extraKnownMarketplaces") {
        let JsValue::Object(members) = &holder.value else {
            continue;
        };
        for (name, entry) in property_order(members) {
            by_name.entry(name.clone()).or_default().push(Declaration {
                name: name.clone(),
                entry: entry.clone(),
                from: holder.scope,
                position: Some(holder.position),
            });
        }
    }
    by_name
}

pub(super) fn member_of(entry: &JsValue, name: &str) -> JsValue {
    entry.get(name).cloned().unwrap_or_default()
}

pub(super) fn auto_update_of(declaration: &Declaration, official: &[String]) -> JsValue {
    match member_of(&declaration.entry, "autoUpdate") {
        JsValue::Undefined | JsValue::Null => JsValue::Bool(
            declaration.name == OFFICIAL_MARKETPLACE
                || (official.contains(&declaration.name)
                    && !is_official_but_off(&declaration.name)),
        ),
        set @ (JsValue::Bool(_)
        | JsValue::Number(_)
        | JsValue::String(_)
        | JsValue::Array(_)
        | JsValue::Object(_)) => set,
    }
}

pub(super) fn registration(
    declaration: &Declaration,
    official: &[String],
    status: RegistrationStatus,
    issues: Vec<PluginIssue>,
) -> Registration {
    let fixed = matches!(
        member_of(&declaration.entry, "autoUpdate"),
        JsValue::Bool(_)
    );
    Registration {
        name: declaration.name.clone(),
        entry: PlannedEntry {
            source: planned_source(member_of(&declaration.entry, "source"), declaration.from),
            auto_update: auto_update_of(declaration, official),
        },
        from: declaration.from,
        status,
        implied: false,
        auto_update_fixed: status == RegistrationStatus::Register
            && declaration.from == PolicyScope::Managed
            && fixed,
        auto_update_from: declaration
            .position
            .filter(|_| fixed)
            .map(|position| SettingsFile {
                scope: declaration.from,
                position,
            }),
        issues,
    }
}

/// The entry that precedence picked: it must name a marketplace and pass the allowlist and
/// blocklist.
pub(super) fn decide(
    declaration: &Declaration,
    context: &RegistryContext,
    official: &[String],
) -> Registration {
    let source = member_of(&declaration.entry, "source");
    let problems = registration_problems(&declaration.name, &source);
    if !problems.is_empty() {
        return registration(declaration, official, RegistrationStatus::Invalid, problems);
    }
    let verdict = context.check(&source);
    if verdict.allowed {
        return registration(
            declaration,
            official,
            RegistrationStatus::Register,
            Vec::new(),
        );
    }
    let path = format!("extraKnownMarketplaces.{}.source", declaration.name);
    let message = verdict.message.unwrap_or_default();
    registration(
        declaration,
        official,
        RegistrationStatus::RefusedByAllowlist,
        vec![error(&path, &message)],
    )
}

/// One name across the files. An entry in an untrusted folder is "ignored without a message", as
/// if it were not there, so the highest entry left decides and replaces every lower one whole
/// (settings-reference.md: "inherits none of its fields"). Whether that entry then passes the
/// policy does not bring a lower one back (spec/judgments.md).
pub(super) fn plan_name(
    entries: &[Declaration],
    context: &RegistryContext,
    official: &[String],
) -> Vec<Registration> {
    let mut trusted = Vec::with_capacity(entries.len());
    for entry in entries {
        trusted.push(trust(entry.from, context));
    }
    let winner = trusted.iter().position(|one| *one);
    let mut planned = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        if Some(index) == winner {
            planned.push(decide(entry, context, official));
            continue;
        }
        let status = if trusted.get(index).copied().unwrap_or(false) {
            RegistrationStatus::Shadowed
        } else {
            RegistrationStatus::IgnoredUntrusted
        };
        planned.push(registration(entry, official, status, Vec::new()));
    }
    planned
}

/// The highest scope whose `enabledPlugins` turns on a plugin of the official marketplace.
pub(super) fn official_enabled_by(view: &dyn PolicyView) -> Option<PolicyScope> {
    let enabled = view.get("enabledPlugins");
    let ids: Vec<String> = match &enabled {
        Some(JsValue::Object(members)) => property_order(members)
            .into_iter()
            .map(|(id, _)| id.clone())
            .collect(),
        _ => Vec::new(),
    };
    let mut highest: Option<PolicyScope> = None;
    for id in ids {
        if parse_plugin_id(&id).is_none_or(|parsed| parsed.origin != OFFICIAL_MARKETPLACE) {
            continue;
        }
        let decision = enabled_plugin(view, &id, true);
        if let (true, DecidedBy::Scope(scope)) = (decision.on, decision.decided_by)
            && highest.is_none_or(|known| rank_of(scope) > rank_of(known))
        {
            highest = Some(scope);
        }
    }
    highest
}

/// Whether a declaration was read at all: an ignored one is as if absent, any other one names the
/// marketplace.
pub(super) const fn is_read(status: RegistrationStatus) -> bool {
    !matches!(status, RegistrationStatus::IgnoredUntrusted)
}

pub(super) fn has_effective_entry(planned: Option<&Vec<Registration>>) -> bool {
    planned.is_some_and(|planned| planned.iter().any(|each| is_read(each.status)))
}
