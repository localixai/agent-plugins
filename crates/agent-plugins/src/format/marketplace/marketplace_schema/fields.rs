//! Part of the port of `src/format/marketplace/marketplace-schema.ts`: the top level's fields: an
//! unknown key, a string list, the renames, the name and the plugins.

use super::{Read, absent, fail, is_string, mismatch, missing, ok};
use crate::format::issues::{PluginIssue, error, warning};
use crate::format::marketplace::renames::Renames;
use crate::format::validate::unknown_fields::{FieldSite, unknown_field_finding};
use crate::js::{JsValue, property_order};

/// The warning for a key Claude Code does not read, at `path`: the docs quote its plain form
/// (`Unknown field '<key>'`); the oracle adds where the key probably comes from (docs/SPEC.md).
#[must_use]
pub fn unknown_field(key: &str, path: &str, known: &[&str]) -> PluginIssue {
    let known: Vec<String> = known.iter().map(|known| (*known).to_owned()).collect();
    let found = unknown_field_finding(key, &known, path, FieldSite::Other);
    warning(&found.path, &found.message)
}

pub(super) fn read_string_list(value: &JsValue, path: &str) -> Read<Vec<String>> {
    if value.is_undefined() {
        return absent();
    }
    let Some(items) = value.as_array() else {
        return fail(vec![mismatch(path, "array", value)]);
    };
    if let Some(bad) = items.iter().position(|item| !item.is_string()) {
        return fail(vec![mismatch(
            &format!("{path}[{bad}]"),
            "string",
            items.get(bad).unwrap_or(&JsValue::Undefined),
        )]);
    }
    ok(items.iter().filter_map(is_string).collect())
}

/// `renames`: old plugin name to the new one, or `null` for a plugin that was removed.
pub(super) fn read_renames(value: &JsValue) -> Read<Renames> {
    if value.is_undefined() {
        return absent();
    }
    let JsValue::Object(members) = value else {
        return fail(vec![mismatch("renames", "object", value)]);
    };
    let mut entries = Renames::new();
    for (old, target) in property_order(members) {
        match target {
            JsValue::Null => entries.insert(old.clone(), None),
            JsValue::String(text) => entries.insert(old.clone(), Some(text.clone())),
            JsValue::Undefined
            | JsValue::Bool(_)
            | JsValue::Number(_)
            | JsValue::Array(_)
            | JsValue::Object(_) => {
                return fail(vec![mismatch(
                    &format!("renames.{old}"),
                    "string or null",
                    target,
                )]);
            }
        };
    }
    ok(entries)
}

/// `name`: required; empty is "Marketplace must have a name"; the grammar is the caller's.
pub(super) fn read_name(value: &JsValue) -> Read<String> {
    if value.is_undefined() {
        return fail(vec![missing("name", "string")]);
    }
    let Some(name) = value.as_str() else {
        return fail(vec![mismatch("name", "string", value)]);
    };
    if name.is_empty() {
        return fail(vec![error("name", "Marketplace must have a name")]);
    }
    ok(name.to_owned())
}

/// `plugins`: required array, handed on as it is.
pub(super) fn read_plugins(value: &JsValue) -> Read<Vec<JsValue>> {
    if value.is_undefined() {
        return fail(vec![missing("plugins", "array")]);
    }
    value.as_array().map_or_else(
        || fail(vec![mismatch("plugins", "array", value)]),
        |items| ok(items.clone()),
    )
}
