//! Ported from `src/format/marketplace/entry-display.ts` at sha256:e8dc670b828c, held to its vectors.
//!
//! The two entry fields whose problems do not drop an entry at load (spec §15.4, §15.5.3; Judgment
//! J15.15): a display field of the wrong type, or a `homepage` that is not a URL, keeps the entry
//! listed but makes it invalid to install; a malformed `engines` is ignored and the entry installs.
//! A validator reports both as `claude plugin validate` does.

use serde::{Deserialize, Serialize};

use super::types::ReadMode;
use crate::format::engines::{EnginesRead, engines_findings, read_engines};
use crate::format::issues::PluginIssue;
use crate::js::{JsValue, slice_code_units};

/// The display fields of `plugin.json` (§2.1 item 3) as an entry carries them.
const DISPLAY_KEYS: [&str; 8] = [
    "$schema",
    "displayName",
    "description",
    "author",
    "homepage",
    "repository",
    "license",
    "keywords",
];

/// The display field an issue at `path` is about, when it is one.
fn display_key_of(path: &str, base: &str) -> Option<&'static str> {
    DISPLAY_KEYS.into_iter().find(|key| {
        let at = format!("{base}.{key}");
        path == at || path.starts_with(&format!("{at}.")) || path.starts_with(&format!("{at}["))
    })
}

/// What `splitDisplayIssues` gives.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DisplaySplit {
    /// The issues an entry is read with.
    pub issues: Vec<PluginIssue>,
    /// At load, each display problem as `<field>: <problem>`; the entry is kept and refuses to install.
    pub invalid: Vec<String>,
}

/// At load, the display fields' errors leave the issues and become the entry's `invalid` list.
#[must_use]
pub fn split_display_issues(issues: Vec<PluginIssue>, base: &str, mode: ReadMode) -> DisplaySplit {
    if mode == ReadMode::Validate {
        return DisplaySplit {
            issues,
            invalid: Vec::new(),
        };
    }
    let mut kept = Vec::new();
    let mut invalid = Vec::new();
    for found in issues {
        if display_key_of(&found.path, base).is_some() {
            let field = slice_code_units(&found.path, base.encode_utf16().count() + 1, None);
            invalid.push(format!("{field}: {}", found.message));
        } else {
            kept.push(found);
        }
    }
    DisplaySplit {
        issues: kept,
        invalid,
    }
}

/// `engines`: the validator's findings in `validate` mode; what loading takes from it either way.
#[must_use]
pub fn read_entry_engines(
    value: &JsValue,
    base: &str,
    mode: ReadMode,
) -> (Option<EnginesRead>, Vec<PluginIssue>) {
    if value.is_undefined() {
        return (None, Vec::new());
    }
    let issues = if mode == ReadMode::Validate {
        engines_findings(value, &format!("{base}.engines"))
            .into_iter()
            .map(|found| PluginIssue {
                severity: found.severity,
                path: found.path,
                message: found.message,
                guidance: None,
            })
            .collect()
    } else {
        Vec::new()
    };
    let read = read_engines(value);
    let engines = (read.range.is_some() || read.invalid.is_some()).then_some(read);
    (engines, issues)
}

/// An entry as far as `invalidEntryMessage` reads it.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct WithInvalid {
    /// The entry's display-field problems.
    #[serde(default)]
    pub invalid: Option<Vec<String>>,
}

/// Why installing this entry fails (§15.5.3): `This plugin's marketplace entry is invalid:` and its
/// problems joined by `, `; `undefined` for an entry that installs.
#[must_use]
pub fn invalid_entry_message(entry: &WithInvalid) -> Option<String> {
    let problems = entry.invalid.as_deref().unwrap_or_default();
    if problems.is_empty() {
        None
    } else {
        Some(format!(
            "This plugin's marketplace entry is invalid: {}",
            problems.join(", ")
        ))
    }
}

crate::registry::exports! {
    "format/marketplace/entry-display" {
        "splitDisplayIssues" => ok |issues: Vec<PluginIssue>, base: String, mode: ReadMode| split_display_issues(issues, &base, mode);
        "readEntryEngines" => ok |value: JsValue, base: String, mode: ReadMode| {
            #[derive(serde::Serialize)]
            struct Read {
                #[serde(skip_serializing_if = "Option::is_none")]
                engines: Option<EnginesRead>,
                issues: Vec<PluginIssue>,
            }
            let (engines, issues) = read_entry_engines(&value, &base, mode);
            Read { engines, issues }
        };
        "invalidEntryMessage" => ok |entry: WithInvalid| invalid_entry_message(&entry);
    }
}
