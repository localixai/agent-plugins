//! Ported from `src/format/network.ts` at sha256:9f3337c0d0f2, held to its vectors.
//!
//! `network` of `plugin.json` (spec §2.4, Judgment J2.10): the hosts a plugin says it reaches,
//! `{ "hosts": [ … ] }`, each in `sandbox.network.allowedDomains` syntax. It neither allows nor
//! blocks a host; `claude plugin validate` lists them (§17.13.4). Every problem is a warning and the
//! value, or the one host, is ignored at load.

use std::sync::LazyLock;

use indexmap::IndexSet;
use regex::Regex;

use super::validate::finding::{Finding, warning_at};
use crate::js::{JsValue, Pattern, property_order, regex_test};

const NOT_A_LIST: &str = "'network' must be an object with a list of hosts, such as { \"hosts\": [\"api.example.com\"] }. It will be ignored at load time.";

/// The spec quotes the start of the host warning only; the rest is the kit's (spec/judgments.md,
/// J2.10).
const NOT_A_HOST: &str = "Must be a host as sandbox.network.allowedDomains takes it, such as \"api.example.com\" or \"*.example.com\", without a scheme or path. It will be ignored at load time.";

/// A host as `allowedDomains` takes it: plain ASCII labels, an optional leading `*.` wildcard, no
/// scheme, port or path (the kit's reading of the syntax, spec/judgments.md).
static HOST: Pattern = LazyLock::new(|| {
    Regex::new(
        r"^(?:\*\.)?[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?)*$",
    )
    .ok()
});

fn is_host(value: &JsValue) -> bool {
    value.as_str().is_some_and(|text| regex_test(&HOST, text))
}

/// `value.hosts` when `value` is a record whose `hosts` is an array.
fn hosts_of(value: &JsValue) -> Option<&Vec<JsValue>> {
    value.as_object()?.get("hosts")?.as_array()
}

/// The declared hosts that load: the well-formed ones, in order, each once.
#[must_use]
pub fn declared_hosts(value: &JsValue) -> Vec<String> {
    let Some(hosts) = hosts_of(value) else {
        return Vec::new();
    };
    hosts
        .iter()
        .filter(|host| is_host(host))
        .filter_map(|host| host.as_str().map(str::to_owned))
        .collect::<IndexSet<String>>()
        .into_iter()
        .collect()
}

/// The validator's warnings for a `network` value.
#[must_use]
pub fn network_findings(value: &JsValue) -> Vec<Finding> {
    let (Some(members), Some(hosts)) = (value.as_object(), hosts_of(value)) else {
        return vec![warning_at("network", NOT_A_LIST)];
    };
    let unknown = property_order(members)
        .into_iter()
        .filter(|(key, _)| key.as_str() != "hosts")
        .map(|(key, _)| {
            warning_at(
                &format!("network.{key}"),
                &format!("Unknown field '{key}'. Claude Code ignores it at load time."),
            )
        });
    let mut found: Vec<Finding> = hosts
        .iter()
        .enumerate()
        .filter(|(_, host)| !is_host(host))
        .map(|(index, _)| warning_at(&format!("network.hosts[{index}]"), NOT_A_HOST))
        .collect();
    found.extend(unknown);
    found
}

crate::registry::exports! {
    "format/network" {
        "declaredHosts" => ok |value: JsValue| declared_hosts(&value);
        "networkFindings" => ok |value: JsValue| network_findings(&value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_pattern_compiles() {
        assert!(HOST.is_some());
        assert!(is_host(&JsValue::from("*.example.com")));
        assert!(!is_host(&JsValue::from("https://example.com")));
    }
}
