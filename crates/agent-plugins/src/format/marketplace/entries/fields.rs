//! Part of the port of `src/format/marketplace/entries.ts`: reading an entry's name, source and
//! fields.

use super::{EntryReading, EntrySlot, SourceParser, SourceReading};
use crate::format::defined::defined;
use crate::format::engines::EnginesRead;
use crate::format::issues::{PluginIssue, error, warning};
use crate::format::manifest_schema::MANIFEST_SCHEMAS;
use crate::format::marketplace::entry_checks::{NameReports, name_reports};
use crate::format::marketplace::entry_display::read_entry_engines;
use crate::format::marketplace::entry_schema::EntryFields;
use crate::format::marketplace::marketplace_schema::type_name;
use crate::format::marketplace::relevance::read_relevance;
use crate::format::marketplace::schema_issues::zod_issues;
use crate::format::marketplace::types::{ReadMode, Relevance};
use crate::js::{JsObject, JsValue};
use crate::protocol::is_record::is_record;
use serde::de::DeserializeOwned;

pub(super) fn dropped(issues: Vec<PluginIssue>) -> EntryReading {
    EntryReading {
        entry: None,
        issues,
        schema_sound: Some(false),
    }
}

/// `name`: required, and an install id (letters, digits, `.`, `_`, `-`). A wrong type is the field reader's report.
pub(super) fn read_name(raw: &JsObject, base: &str, slot: &EntrySlot) -> NameReports {
    let path = format!("{base}.name");
    let name = raw.get("name").unwrap_or(&JsValue::Undefined);
    if name.is_undefined() {
        return NameReports {
            shape: vec![error(
                &path,
                "Invalid input: expected string, received undefined",
            )],
            reserved: Vec::new(),
        };
    }
    let Some(name) = name.as_str() else {
        return NameReports {
            shape: Vec::new(),
            reserved: Vec::new(),
        };
    };
    name_reports(
        name,
        &path,
        slot.mode.unwrap_or(ReadMode::Load),
        slot.context.marketplace_name.as_deref(),
    )
}

/// `source`: required, a string or an object; what it means is the parser's.
pub(super) fn read_source(
    raw: &JsValue,
    slot: &EntrySlot,
    base: &str,
    parse: &dyn SourceParser,
) -> SourceReading {
    if raw.is_string() || is_record(raw) {
        return parse.parse(raw, slot);
    }
    SourceReading {
        source: None,
        issues: vec![error(&format!("{base}.source"), "Invalid input")],
    }
}

/// A free-form object field: anything else is a warning and the value is dropped, as Claude Code does.
pub(super) fn object_or_warning(
    value: &JsValue,
    path: &str,
    expected: &str,
) -> (Option<JsObject>, Vec<PluginIssue>) {
    if value.is_undefined() {
        return (None, Vec::new());
    }
    if let Some(members) = value.as_object().filter(|_| is_record(value)) {
        return (Some(members.clone()), Vec::new());
    }
    let key = path.rsplit_once('.').map_or(path, |(_, key)| key);
    let message = format!(
        "'{key}' must be {expected}; got {}. It will be ignored at load time.",
        type_name(value)
    );
    (None, vec![warning(path, &message)])
}

/// `experimental`: an object of component declarations, `themes`, `monitors` and `evals`.
pub(super) fn read_experimental(raw: &JsValue, path: &str) -> (Option<JsValue>, Vec<PluginIssue>) {
    let (object, issues) =
        object_or_warning(raw, path, "an object containing component declarations");
    let Some(object) = object else {
        return (None, issues);
    };
    let Some(schema) = MANIFEST_SCHEMAS.get("experimental") else {
        return (None, Vec::new());
    };
    match schema.safe_parse(&JsValue::Object(object)) {
        Ok(parsed) => (Some(parsed), Vec::new()),
        Err(failure) => (None, zod_issues(&failure, path)),
    }
}

/// The fields an entry reads with a reader of their own.
pub(super) struct Apart {
    pub(super) metadata: Option<JsObject>,
    pub(super) experimental: Option<JsValue>,
    pub(super) relevance: Option<Relevance>,
    pub(super) engines: Option<EnginesRead>,
    pub(super) issues: Vec<PluginIssue>,
    pub(super) advisory: Vec<PluginIssue>,
}

pub(super) fn read_apart(raw: &JsObject, base: &str, slot: &EntrySlot) -> Apart {
    let member = |key: &str| raw.get(key).unwrap_or(&JsValue::Undefined);
    let metadata = object_or_warning(
        member("metadata"),
        &format!("{base}.metadata"),
        "a free-form object",
    );
    let experimental = read_experimental(member("experimental"), &format!("{base}.experimental"));
    let relevance = read_relevance(member("relevance"), &format!("{base}.relevance"));
    let engines = read_entry_engines(member("engines"), base, slot.mode.unwrap_or(ReadMode::Load));
    let mut issues = metadata.1;
    issues.extend(experimental.1);
    issues.extend(relevance.issues);
    Apart {
        metadata: metadata.0,
        experimental: experimental.0,
        relevance: relevance.relevance,
        engines: engines.0,
        issues,
        advisory: engines.1,
    }
}

/// A parsed field as the entry holds it.
pub(super) fn field<T: DeserializeOwned>(fields: &EntryFields, key: &str) -> Option<T> {
    fields
        .get(key)
        .filter(|value| !value.is_undefined())
        .and_then(|value| T::deserialize(value.clone()).ok())
}

/// `defined({ key: fields.key, … })` over the keys named, in their order.
pub(super) fn picked(fields: &EntryFields, keys: &[&str]) -> JsObject {
    defined(
        keys.iter()
            .map(|key| {
                let value = fields.get(*key).cloned().unwrap_or(JsValue::Undefined);
                ((*key).to_owned(), value)
            })
            .collect(),
    )
}

pub(super) const COMPONENT_KEYS: [&str; 15] = [
    "commands",
    "agents",
    "skills",
    "hooks",
    "outputStyles",
    "themes",
    "mcpServers",
    "lspServers",
    "userConfig",
    "channels",
    "settings",
    "workflows",
    "monitors",
    "experimental",
    "types",
];
pub(super) const DISPLAY_KEYS: [&str; 5] =
    ["author", "homepage", "repository", "license", "keywords"];
