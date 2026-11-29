//! Ported from `src/format/marketplace/entries.ts` at sha256:17d67ac16132, held to its vectors.
//!
//! Reading one plugin entry of `marketplace.json` (plugins/marketplace-reference.md, "Plugin
//! entries" and "Validation messages"): an entry with an error is dropped alone, a warning keeps it.
//! `source` is handed to the plugin source parser (`parsePluginSource`), which this reader takes as a
//! parameter so the two are written and tested apart.
//!
//! The parser is a `SourceParser`, answered at once as the TypeScript's is. `EntrySlot` and `EntryReading` are `src/format/marketplace/marketplace.ts`'s
//! types, declared here, where the crate first needs them.

use serde::{Deserialize, Serialize};

use super::entry_checks::{HeaderFields, header_issues, version_issues};
use super::entry_display::{DisplaySplit, split_display_issues};
use super::entry_schema::{ENTRY_KEYS, EntryFields, is_entry_key, read_entry_fields};
use super::marketplace_schema::{mismatch, unknown_field};
use super::types::{MarketplaceContext, MarketplaceEntry, PluginSource, ReadMode};
use crate::format::issues::{PluginIssue, blocks_loading};
use crate::js::{JsObject, JsValue, property_order};
use crate::protocol::is_record::is_record;

mod fields;
use fields::{
    Apart, COMPONENT_KEYS, DISPLAY_KEYS, dropped, field, picked, read_apart, read_name, read_source,
};

/// What reading one entry gave: the entry when it loads, and what was found either way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryReading {
    /// The entry, when it loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<MarketplaceEntry>,
    /// What was found.
    pub issues: Vec<PluginIssue>,
    /// The entry's fields pass the schema; absent is taken as true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_sound: Option<bool>,
}

/// Where an entry stands in its marketplace.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntrySlot {
    /// Its index in `plugins`.
    pub index: u32,
    /// `metadata.pluginRoot`: the directory bare relative sources resolve under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_root: Option<String>,
    /// What the host knows about the marketplace.
    pub context: MarketplaceContext,
    /// `load` unless the marketplace is being validated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ReadMode>,
}

/// What a plugin source parser returns: the source, or `undefined` with the issues that say why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceReading {
    /// The source, when it parsed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<PluginSource>,
    /// What was found.
    pub issues: Vec<PluginIssue>,
}

/// `SourceParser`: `(raw, slot) => SourceReading`.
pub trait SourceParser: Send + Sync {
    /// The source `raw` describes at `slot`.
    fn parse(&self, raw: &JsValue, slot: &EntrySlot) -> SourceReading;
}

impl<F: Fn(&JsValue, &EntrySlot) -> SourceReading + Send + Sync> SourceParser for F {
    fn parse(&self, raw: &JsValue, slot: &EntrySlot) -> SourceReading {
        self(raw, slot)
    }
}

fn build(
    Parts {
        fields,
        name,
        source,
        invalid,
    }: Parts,
    apart: Apart,
) -> MarketplaceEntry {
    // `experimental` is the one component read apart: laid over the fields, in its place.
    let mut components = fields.clone();
    components.insert(
        "experimental".to_owned(),
        apart.experimental.unwrap_or(JsValue::Undefined),
    );
    MarketplaceEntry {
        name,
        source,
        strict: field(&fields, "strict").unwrap_or(true),
        description: field(&fields, "description"),
        version: field(&fields, "version"),
        category: field(&fields, "category"),
        tags: field(&fields, "tags"),
        relevance: apart.relevance,
        dependencies: field(&fields, "dependencies"),
        default_enabled: field(&fields, "defaultEnabled"),
        display_name: field(&fields, "displayName"),
        metadata: apart.metadata,
        headers: field(&fields, "headers"),
        headers_helper: field(&fields, "headersHelper"),
        engines: apart.engines,
        invalid: (!invalid.is_empty()).then_some(invalid),
        components: picked(&components, &COMPONENT_KEYS),
        display: picked(&fields, &DISPLAY_KEYS),
    }
}

/// What a readable entry is made of: its fields, its name and its source.
struct Parts {
    fields: EntryFields,
    name: String,
    source: PluginSource,
    /// The display-field problems that make the entry invalid to install (J15.15).
    invalid: Vec<String>,
}

/// The reports that need the parsed fields and the parsed source together.
fn cross_issues(parts: &Parts, slot: &EntrySlot, base: &str, sound: bool) -> Vec<PluginIssue> {
    let header = HeaderFields {
        name: parts.name.clone(),
        strict: field(&parts.fields, "strict").unwrap_or(true),
        headers: parts.fields.get("headers").cloned().unwrap_or_default(),
        headers_helper: parts
            .fields
            .get("headersHelper")
            .cloned()
            .unwrap_or_default(),
    };
    let manifest = slot
        .context
        .plugin_manifests
        .as_ref()
        .and_then(|manifests| {
            manifests
                .entries
                .iter()
                .find(|(index, _)| *index == slot.index)
        })
        .map_or(JsValue::Undefined, |(_, manifest)| manifest.clone());
    let mut issues = header_issues(&header, &parts.source, base);
    // An entry the schema already rejects is not compared with its manifest (oracle 2.1.319).
    if sound {
        let version: Option<String> = field(&parts.fields, "version");
        issues.extend(version_issues(
            version.as_deref(),
            &parts.source,
            &manifest,
            base,
        ));
    }
    issues
}

fn unknown_keys(raw: &JsObject, base: &str) -> Vec<PluginIssue> {
    let known: Vec<&str> = ENTRY_KEYS.iter().map(String::as_str).collect();
    property_order(raw)
        .into_iter()
        .filter(|(key, _)| !is_entry_key(key))
        .map(|(key, _)| unknown_field(key, &format!("{base}.{key}"), &known))
        .collect()
}

/// Reads one raw `plugins[i]`; never throws.
pub fn read_entry(
    raw: &JsValue,
    slot: &EntrySlot,
    parse_source: &dyn SourceParser,
) -> EntryReading {
    let base = format!("plugins[{}]", slot.index);
    let Some(members) = raw.as_object().filter(|_| is_record(raw)) else {
        return dropped(vec![mismatch(&base, "object", raw)]);
    };
    let read = read_entry_fields(members, &base);
    let DisplaySplit {
        issues: field_issues,
        invalid,
    } = split_display_issues(read.issues, &base, slot.mode.unwrap_or(ReadMode::Load));
    let source_raw = members.get("source").unwrap_or(&JsValue::Undefined);
    let source = read_source(source_raw, slot, &base, parse_source);
    let apart = read_apart(members, &base, slot);
    let named = read_name(members, &base, slot);
    let mut gating: Vec<PluginIssue> = named.shape.clone();
    gating.extend(field_issues.iter().cloned());
    gating.extend(source.issues.iter().cloned());
    gating.extend(apart.issues.iter().cloned());
    let mut issues: Vec<PluginIssue> = named.shape;
    issues.extend(named.reserved);
    issues.extend(field_issues);
    issues.extend(source.issues);
    issues.extend(apart.issues.iter().cloned());
    issues.extend(apart.advisory.iter().cloned());
    issues.extend(unknown_keys(members, &base));
    // The reserved-name ruling does not stop the comparison with the entry's manifest (oracle 2.1.319).
    let sound = !blocks_loading(&gating);
    let name: Option<String> = read
        .fields
        .as_ref()
        .and_then(|fields| field(fields, "name"));
    let (Some(fields), Some(name), Some(source)) = (read.fields, name, source.source) else {
        return dropped(issues);
    };
    let parts = Parts {
        fields,
        name,
        source,
        invalid,
    };
    issues.extend(cross_issues(&parts, slot, &base, sound));
    if blocks_loading(&issues) {
        return EntryReading {
            entry: None,
            issues,
            schema_sound: Some(sound),
        };
    }
    EntryReading {
        entry: Some(build(parts, apart)),
        issues,
        schema_sound: None,
    }
}
