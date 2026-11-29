//! Part of the port of `src/loading/validate/marketplace-target.ts`: how an entry's issues are
//! dotted and counted, and the folder the validator reads.

use super::MARKETPLACE_FILE;
use crate::format::issues::{PluginIssue, Severity};
use crate::format::validate::finding::ValidationIssue;
use crate::js::JsValue;
use serde::Serialize;

/// The schema's own errors name their place with dots (`plugins.0.source`), the validator's checks
/// with brackets (`plugins[0].source`); the kit reads both through one reader, so a schema error is
/// recognised by its wording (oracle 2.1.319).
pub(super) const SCHEMA_ERROR: [&str; 5] = [
    "Invalid input",
    "Invalid string",
    "Invalid key",
    "Unrecognized key",
    "Plugin name cannot contain spaces",
];

/// `path.replaceAll(/\[(\d+)\]/g, '.$1')`: each bracketed index written with a dot.
pub(super) fn with_dots(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(open) = rest.find('[') {
        let (before, from) = rest.split_at(open);
        out.push_str(before);
        let after = from.get(1..).unwrap_or("");
        let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let close = after
            .get(digits..)
            .is_some_and(|tail| tail.starts_with(']'));
        if digits > 0 && close {
            out.push('.');
            out.push_str(after.get(..digits).unwrap_or(""));
            rest = after.get(digits + 1..).unwrap_or("");
        } else {
            out.push('[');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

pub(super) fn dotted(issue: PluginIssue) -> ValidationIssue {
    let schema = issue.severity == Severity::Error
        && SCHEMA_ERROR
            .iter()
            .any(|start| issue.message.starts_with(start))
        && issue.path.starts_with("plugins[");
    ValidationIssue {
        severity: issue.severity,
        file: MARKETPLACE_FILE.to_owned(),
        path: if schema {
            with_dots(&issue.path)
        } else {
            issue.path
        },
        message: issue.message,
    }
}

/// Whether the marketplace's own report puts a schema error on entry `index`: its manifest is then
/// not read. The name and source checks are made apart from the schema and do not stop it.
pub(super) fn broken_entry(issues: &[ValidationIssue], index: usize) -> bool {
    let apart = [
        format!("plugins[{index}].name"),
        format!("plugins[{index}].source"),
        format!("plugins.{index}.name"),
        format!("plugins.{index}.source"),
    ];
    let bracketed = format!("plugins[{index}]");
    let dotted = format!("plugins.{index}.");
    issues.iter().any(|issue| {
        if issue.severity != Severity::Error {
            return false;
        }
        let own = issue.path.starts_with(&bracketed) || issue.path.starts_with(&dotted);
        own && !apart.iter().any(|own| issue.path.starts_with(own.as_str()))
    })
}

/// What validating a marketplace folder found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MarketplaceFolder {
    /// The findings.
    pub issues: Vec<ValidationIssue>,
    /// The marketplace is one of Anthropic's own.
    pub official: bool,
}

/// The text of an entry's field, when it is text.
pub(super) fn text_of<'a>(entry: Option<&'a JsValue>, key: &str) -> Option<&'a str> {
    entry.and_then(|entry| entry.as_object()?.get(key)?.as_str())
}
