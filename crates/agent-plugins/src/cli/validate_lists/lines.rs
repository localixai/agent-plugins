//! Part of the port of `src/cli/validate-lists.ts`: the lines `claude plugin validate` prints for
//! the lists.

use super::{
    NamedHost, VALIDATION_PROVIDES_KINDS, ValidationHosts, ValidationProvides,
    ValidationProvidesKind, names_of,
};
use indexmap::IndexMap;

pub(super) const NOT_DECLARED: &str =
    "Hosts not declared: list what these parts reach under \"network.hosts\" in plugin.json";

/// What the `Hosts:` line adds after a host for each source: `(declared)` for the manifest's
/// (§17.13.4).
pub(super) fn source_marks(kind: &str) -> Option<&'static str> {
    (kind == "declared").then_some(" (declared)")
}

/// `api.example.com (declared)` for a host the manifest declares, the bare host for one only code
/// spells.
pub(super) fn host_entry(one: &NamedHost) -> String {
    let mark = one
        .sources
        .iter()
        .find_map(|source| source_marks(&source.kind))
        .unwrap_or("");
    format!("{}{mark}", one.host)
}

/// The text lines after the findings: `Provides:`, then the `Hosts` lines that apply.
#[must_use]
pub fn validation_list_lines(
    provides: &ValidationProvides,
    hosts: &ValidationHosts,
) -> Vec<String> {
    let kinds: Vec<ValidationProvidesKind> = VALIDATION_PROVIDES_KINDS
        .into_iter()
        .filter(|&kind| !names_of(provides, kind).is_empty())
        .collect();
    let mut counts: IndexMap<ValidationProvidesKind, usize> = IndexMap::new();
    for part in &hosts.unread {
        *counts.entry(part.kind).or_insert(0) += 1;
    }
    let mut lines = Vec::new();
    if !kinds.is_empty() {
        lines.push("Provides:".to_owned());
    }
    for &kind in &kinds {
        lines.push(format!(
            "  ❯ {}: {}",
            kind.as_str(),
            names_of(provides, kind).join(", ")
        ));
    }
    if !hosts.named.is_empty() {
        let entries: Vec<String> = hosts.named.iter().map(host_entry).collect();
        lines.push(format!("Hosts: {}", entries.join(", ")));
    }
    if !counts.is_empty() {
        let parts: Vec<String> = counts
            .iter()
            .map(|(&kind, n)| format!("{} ({n})", kind.as_str()))
            .collect();
        lines.push(format!("Hosts not read for: {}", parts.join(", ")));
    }
    if !counts.is_empty() && !hosts.declared.plugin {
        lines.push(NOT_DECLARED.to_owned());
    }
    lines
}
