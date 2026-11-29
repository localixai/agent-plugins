//! Part of the port of `src/marketplace/dependency-graph.ts`: finding the copy of a dependency and
//! checking a declared one.

use super::{GraphFacts, is_enabled, records_of};
use crate::marketplace::dependencies::{
    DependencyIssue, InstalledDependency, check_installed_dependency, dependency_id,
};
use crate::marketplace::semver::satisfies_range;
use crate::marketplace::types::NormalizedDependency;
use serde::{Deserialize, Serialize};

/// What "installed on a host that loads the copy" means for the `--plugin-dir` copy of a
/// dependency.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyLookup {
    /// The Claude Code version being emulated; an entry that names a marketplace matches a local
    /// copy from 2.1.242. Absent means a current one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_version: Option<String>,
    /// The entry names a marketplace itself (`namesMarketplace(item)`), not merely resolves to its
    /// plugin's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names_marketplace: Option<bool>,
}

pub(super) const NAMED_ENTRY_MATCH: &str = ">=2.1.242";

pub(super) fn from_record(id: &str, facts: &GraphFacts) -> Option<InstalledDependency> {
    let records = records_of(id, facts);
    let record = records
        .iter()
        .find(|one| facts.enabled.value(one.scope, id) == Some(true))
        .or_else(|| records.first())?;
    Some(InstalledDependency {
        version: record.version.clone(),
        enabled: is_enabled(id, facts),
        local: None,
    })
}

pub(super) fn local_matches(lookup: &CopyLookup) -> bool {
    lookup.names_marketplace != Some(true)
        || lookup
            .host_version
            .as_deref()
            .is_none_or(|version| satisfies_range(version, NAMED_ENTRY_MATCH))
}

/// The `--plugin-dir` copy of `dep`'s name, when it meets the entry on the host `lookup` names.
#[must_use]
pub fn local_copy_of(
    dep: &NormalizedDependency,
    facts: &GraphFacts,
    lookup: &CopyLookup,
) -> Option<InstalledDependency> {
    let local = facts
        .local_copies
        .as_ref()?
        .iter()
        .find(|copy| copy.name == dep.name)?;
    if !local_matches(lookup) {
        return None;
    }
    Some(InstalledDependency {
        version: local.version.clone(),
        enabled: local.enabled,
        local: Some(true),
    })
}

/// The copy that meets a dependency entry (plugins/dependencies.md, "Test a plugin and its
/// dependency locally"): the one installed from the marketplace, else the `--plugin-dir` copy of
/// the same name. The local copy meets an entry with no marketplace and, from Claude Code 2.1.242,
/// one that names a marketplace; no range is checked against it. Judgment: an installed copy wins
/// over a local one, as "until you install the dependency from its marketplace" puts the local
/// copy first only until then.
#[must_use]
pub fn find_dependency_copy(
    dep: &NormalizedDependency,
    facts: &GraphFacts,
    lookup: &CopyLookup,
) -> Option<InstalledDependency> {
    from_record(&dependency_id(dep), facts).or_else(|| local_copy_of(dep, facts, lookup))
}

/// The load-time check of one declared dependency against what is installed or loaded locally.
#[must_use]
pub fn check_declared_dependency(
    dep: &NormalizedDependency,
    facts: &GraphFacts,
    lookup: &CopyLookup,
) -> Option<DependencyIssue> {
    check_installed_dependency(dep, find_dependency_copy(dep, facts, lookup).as_ref())
}
