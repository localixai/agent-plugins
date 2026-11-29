//! Ported from `src/format/manifest.ts` at sha256:5e1403e9412f, held to its vectors.
//!
//! Reading `.claude-plugin/plugin.json` as Claude Code loads it (plugins/manifest-reference.md):
//! an unrecognized top-level key is stripped with a warning; a key of the wrong type, an unknown key
//! in a strict object, a bad path or an unusable name is an error, and a manifest with an error does
//! not load ("Validation failed … Claude Code reports the same problem when it loads the plugin").

use serde::Serialize;

use crate::format::engines::engines_findings;
use crate::format::issues::{PluginIssue, Severity, blocks_loading, error, warning};
use crate::format::manifest_schema::{
    MANIFEST_SCHEMA, MANIFEST_SCHEMAS, USER_CONFIG_OPTION_SCHEMA, is_manifest_key,
};
use crate::format::names::name_load_issues;
use crate::format::network::network_findings;
use crate::format::plugin_notes::{PluginNote, PluginNoteType, note};
use crate::format::server_paths::without_unread_server_paths;
use crate::format::user_config_refs::USER_CONFIG_KEY;
use crate::format::validate::finding::Finding;
use crate::format::validate::plugin_manifest::{
    ManifestOptions, check_plugin_manifest, manifest_path_findings,
};
use crate::js::{JsObject, JsValue, regex_test, string_of};
use crate::protocol::is_record::is_record;
use crate::zod::ZodError;

/// A manifest read for loading: `manifest` is `undefined` when an error keeps the plugin from loading.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ManifestResult {
    /// The manifest that loaded, or `undefined`.
    #[serde(skip_serializing_if = "JsValue::is_undefined")]
    pub manifest: JsValue,
    /// What was found.
    pub issues: Vec<PluginIssue>,
    /// What the plugin loads with that `claude plugin list` notes, such as an ignored display field.
    pub notes: Vec<PluginNote>,
}

/// The display fields: a value of the wrong type is ignored with a note, and the plugin loads
/// (spec §2.1 item 3, Judgment J2.6).
const DISPLAY: [&str; 8] = [
    "$schema",
    "displayName",
    "description",
    "author",
    "homepage",
    "repository",
    "license",
    "keywords",
];

/// A malformed value loading ignores without a note: `metadata` or `experimental` that is not an
/// object, or an `icon` that is not a string. Claude Code 2.1.330 loads the plugin (Judgment J2.6);
/// the validator warns about the first two and says nothing of `icon`. A wrong value inside an
/// `experimental` object still fails (§2.2).
fn ignored_whole(key: &str, value: &JsValue) -> bool {
    key == "icon" || ((key == "metadata" || key == "experimental") && !is_record(value))
}

/// `"a"`, `"a" and "b"`, `"a", "b" and "c"`: the kit's joining past two (spec/judgments.md).
fn quoted_list(fields: &[String]) -> String {
    let mut quoted: Vec<String> = fields.iter().map(|field| format!("\"{field}\"")).collect();
    let last = quoted.pop().unwrap_or_default();
    if quoted.is_empty() {
        last
    } else {
        format!("{} and {last}", quoted.join(", "))
    }
}

/// The `manifest-field-ignored` note for the display fields loading dropped (§2.1 item 3).
fn ignored_note(fields: &[String]) -> Vec<PluginNote> {
    if fields.is_empty() {
        return Vec::new();
    }
    let verb = if fields.len() == 1 { "is" } else { "are" };
    vec![note(
        PluginNoteType::ManifestFieldIgnored,
        &format!(
            "{} in plugin.json {verb} malformed and ignored. Earlier versions of Claude Code refused this plugin",
            quoted_list(fields)
        ),
    )]
}

/// Keys moved under `experimental` that still load at the top level ("Fields").
const MOVED: [&str; 2] = ["themes", "monitors"];

/// Each problem with the path below the key it is at (`go: Unrecognized key: "foo"`).
fn describe(failure: &ZodError) -> String {
    let text = failure
        .issues
        .iter()
        .map(|found| {
            if found.path().is_empty() {
                found.message().to_owned()
            } else {
                let path: Vec<String> = found.path().iter().map(string_of).collect();
                format!("{}: {}", path.join("."), found.message())
            }
        })
        .collect::<Vec<_>>()
        .join("; ");
    if text.is_empty() {
        "invalid value".to_owned()
    } else {
        text
    }
}

/// `userConfig` reported per option, so the issue names the option at fault.
fn user_config_issues(value: &JsValue) -> Vec<PluginIssue> {
    let JsValue::Object(options) = value else {
        return vec![error(
            "userConfig",
            "Invalid \"userConfig\": expected an object",
        )];
    };
    options
        .iter()
        .flat_map(|(key, option)| {
            let path = format!("userConfig.{key}");
            if !regex_test(&USER_CONFIG_KEY, key) {
                let message =
                    format!("Invalid option key \"{key}\": letters, digits and underscores only");
                return vec![error(&path, &message)];
            }
            match USER_CONFIG_OPTION_SCHEMA.safe_parse(option) {
                Ok(_) => Vec::new(),
                Err(failure) => {
                    let message = format!("Invalid option \"{key}\": {}", describe(&failure));
                    vec![error(&path, &message)]
                }
            }
        })
        .collect()
}

/// `engines` and `network` never fail a plugin (spec §2.4, J2.10): what is wrong is a warning, the
/// value is dropped when it is not an object, and an invalid range becomes a note (`engineNotes`).
fn lenient(key: &str, value: &JsValue) -> Option<Vec<PluginIssue>> {
    let found = match key {
        "engines" if is_record(value) => Vec::new(),
        "engines" => engines_findings(value, "engines"),
        "network" => network_findings(value),
        _ => return None,
    };
    Some(found.into_iter().map(issue_of).collect())
}

const fn is_lenient(key: &str) -> bool {
    matches!(key.as_bytes(), b"engines" | b"network")
}

fn key_issues(key: &str, value: &JsValue) -> Vec<PluginIssue> {
    let Some(schema) = MANIFEST_SCHEMAS.get(key) else {
        return vec![warning(key, &format!("Unknown field \"{key}\""))];
    };
    if let Some(found) = lenient(key, value) {
        return found;
    }
    if let Err(failure) = schema.safe_parse(value) {
        return if key == "userConfig" {
            user_config_issues(value)
        } else {
            vec![error(
                key,
                &format!("Invalid \"{key}\": {}", describe(&failure)),
            )]
        };
    }
    if MOVED.contains(&key) {
        vec![warning(
            key,
            &format!("\"{key}\" belongs under \"experimental\""),
        )]
    } else {
        Vec::new()
    }
}

/// A finding of the validator as the issue loading reports.
fn issue_of(found: Finding) -> PluginIssue {
    PluginIssue {
        severity: found.severity,
        path: found.path,
        message: found.message,
        guidance: None,
    }
}

/// One key's issues as loading keeps them: a display or ignored key's error is not one.
fn load_issues(key: &str, value: &JsValue, found: Vec<PluginIssue>) -> Vec<PluginIssue> {
    if DISPLAY.contains(&key) && blocks_loading(&found) {
        return Vec::new();
    }
    if ignored_whole(key, value) && blocks_loading(&found) {
        return found
            .into_iter()
            .map(|issue| PluginIssue {
                severity: Severity::Warning,
                ..issue
            })
            .collect();
    }
    found
}

/// The keys that load, the issues of all, and the display fields dropped.
struct KeptKeys {
    kept: JsObject,
    issues: Vec<PluginIssue>,
    dropped: Vec<String>,
}

fn keep_keys(raw: &JsObject) -> KeptKeys {
    let mut issues = Vec::new();
    let mut kept = JsObject::new();
    let mut dropped = Vec::new();
    for (key, value) in raw {
        let found = key_issues(key, value);
        let blocks = blocks_loading(&found);
        if DISPLAY.contains(&key.as_str()) && blocks {
            dropped.push(key.clone());
        }
        issues.extend(load_issues(key, value, found));
        let dropped_lenient = is_lenient(key) && !is_record(value);
        if is_manifest_key(key) && !blocks && !dropped_lenient {
            kept.insert(key.clone(), value.clone());
        }
    }
    KeptKeys {
        kept,
        issues,
        dropped,
    }
}

/// `plugin.json` read as Claude Code loads it.
#[must_use]
pub fn read_manifest(raw: &JsValue) -> ManifestResult {
    let JsValue::Object(raw) = raw else {
        return ManifestResult {
            manifest: JsValue::Undefined,
            issues: vec![error("plugin.json", "The manifest is not a JSON object")],
            notes: Vec::new(),
        };
    };
    let (unread, unread_issues) = without_unread_server_paths(raw);
    let KeptKeys {
        kept,
        issues: found,
        dropped,
    } = keep_keys(&unread);
    let mut issues = unread_issues;
    issues.extend(found);
    let notes = ignored_note(&dropped);
    let Some(JsValue::String(name)) = kept.get("name") else {
        if !issues.iter().any(|found| found.path == "name") {
            issues.push(error("name", "The manifest has no \"name\""));
        }
        return ManifestResult {
            manifest: JsValue::Undefined,
            issues,
            notes,
        };
    };
    issues.extend(name_load_issues(name));
    // Every kept key passed its own schema, so the whole parses.
    let parsed = MANIFEST_SCHEMA.safe_parse(&JsValue::Object(kept.clone()));
    // An error so far, or a whole that does not parse: nothing loads.
    let (false, Ok(manifest)) = (blocks_loading(&issues), parsed) else {
        return ManifestResult {
            manifest: JsValue::Undefined,
            issues,
            notes,
        };
    };
    issues.extend(manifest_path_findings(&kept).into_iter().map(issue_of));
    ManifestResult {
        manifest: if blocks_loading(&issues) {
            JsValue::Undefined
        } else {
            manifest
        },
        issues,
        notes,
    }
}

/// `claude plugin validate` on a parsed `plugin.json`: the validator's findings and what the inline
/// `hooks` and `mcpServers` hold (`checkPluginManifest`, the one rule set).
#[must_use]
pub fn validate_manifest(raw: &JsValue) -> Vec<PluginIssue> {
    let checks = check_plugin_manifest(raw, &ManifestOptions::default());
    checks
        .findings
        .into_iter()
        .chain(checks.inline)
        .map(issue_of)
        .collect()
}

crate::registry::exports! {
    "format/manifest" {
        "readManifest" => ok |raw: JsValue| read_manifest(&raw);
        "validateManifest" => ok |raw: JsValue| validate_manifest(&raw);
    }
}
