//! Part of the port of `src/cli/plugin-list.ts`: the JSON output: an installed plugin's sizes and
//! fields, and an available plugin's.

use super::{
    AvailablePlugin, DataSize, DataSizeSelector, ListOptions, ListedPlugin, is_other_suffix,
    suffix_of,
};
use crate::js::{JsObject, JsValue, number_to_string, to_fixed};

pub(super) const KILO: f64 = 1024.0;

/// `human` of `dataDirSize`: the byte count in the largest binary unit that keeps it above 1.
pub(super) fn human_bytes(bytes: f64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes;
    let mut unit = 0;
    while value >= KILO && unit < units.len() - 1 {
        value /= KILO;
        unit += 1;
    }
    if unit == 0 {
        format!("{} B", number_to_string(bytes))
    } else {
        format!(
            "{} {}",
            to_fixed(value, 1),
            units.get(unit).copied().unwrap_or("")
        )
    }
}

/// Whether a plugin keeps a saved data directory: "Marketplace installs only".
pub(super) fn is_marketplace_install(plugin: &ListedPlugin) -> bool {
    !is_other_suffix(suffix_of(&plugin.id))
}

pub(super) fn size_fields(plugin: &ListedPlugin, options: &ListOptions) -> JsObject {
    let wanted = match &options.data_size {
        Some(DataSizeSelector::Every(every)) => *every,
        Some(DataSizeSelector::One(id)) => *id == plugin.id,
        None => false,
    };
    let found = options
        .sizes
        .as_ref()
        .and_then(|sizes| sizes.get(&plugin.id))
        .and_then(Option::as_ref);
    let mut fields = JsObject::new();
    let Some(found) = found else {
        return fields;
    };
    if !wanted || !is_marketplace_install(plugin) {
        return fields;
    }
    match found {
        DataSize::Unreadable(text) if text == "unreadable" => {
            fields.insert("dataDirUnreadable".to_owned(), true.into());
        }
        DataSize::Measured { bytes } if *bytes > 0.0 => {
            fields.insert(
                "dataDirSize".to_owned(),
                JsValue::from([
                    ("bytes", JsValue::Number(*bytes)),
                    ("human", human_bytes(*bytes).into()),
                ]),
            );
        }
        DataSize::Unreadable(_) | DataSize::Measured { .. } => {}
    }
    fields
}

/// The fields of an object that are set; an empty list of errors or notes does not "apply" either.
pub(super) fn present(fields: Vec<(&str, Option<JsValue>)>) -> JsObject {
    let mut kept = JsObject::new();
    for (key, value) in fields {
        let Some(value) = value else { continue };
        let empty = matches!(&value, JsValue::Array(items) if items.is_empty());
        if !empty {
            kept.insert(key.to_owned(), value);
        }
    }
    kept
}

pub(super) fn text(value: Option<&String>) -> Option<JsValue> {
    value.map(|text| JsValue::String(text.clone()))
}

pub(super) fn strings(values: Option<&Vec<String>>) -> Option<JsValue> {
    values.map(|items| JsValue::Array(items.iter().cloned().map(JsValue::String).collect()))
}

pub(super) fn objects(values: Option<&Vec<JsObject>>) -> Option<JsValue> {
    values.map(|items| JsValue::Array(items.iter().cloned().map(JsValue::Object).collect()))
}

/// One installed plugin as a JSON object, only the fields that apply.
#[must_use]
pub fn installed_json(plugin: &ListedPlugin, options: &ListOptions) -> JsObject {
    let mut fields = present(vec![
        ("id", Some(plugin.id.clone().into())),
        ("version", Some(plugin.version.clone().into())),
        ("scope", Some(plugin.scope.clone().into())),
        ("enabled", Some(plugin.enabled.into())),
        (
            "installPath",
            if plugin.read_from_folder.is_none() {
                text(plugin.install_path.as_ref())
            } else {
                None
            },
        ),
        ("readFromFolder", text(plugin.read_from_folder.as_ref())),
        ("folderVersion", text(plugin.folder_version.as_ref())),
        ("installedAt", text(plugin.installed_at.as_ref())),
        ("lastUpdated", text(plugin.last_updated.as_ref())),
        ("projectPath", text(plugin.project_path.as_ref())),
        (
            "mcpServers",
            plugin.mcp_servers.clone().map(JsValue::Object),
        ),
        ("errors", strings(plugin.errors.as_ref())),
        ("notes", strings(plugin.notes.as_ref())),
        ("errorDetails", objects(plugin.error_details.as_ref())),
        ("noteDetails", objects(plugin.note_details.as_ref())),
        ("hasUserConfig", plugin.has_user_config.map(JsValue::Bool)),
        ("projectEnabled", plugin.project_enabled.map(JsValue::Bool)),
    ]);
    fields.extend(size_fields(plugin, options));
    fields
}

/// The `available` entry.
#[must_use]
pub fn available_json(plugin: &AvailablePlugin) -> JsObject {
    present(vec![
        ("pluginId", Some(plugin.plugin_id.clone().into())),
        ("name", Some(plugin.name.clone().into())),
        (
            "marketplaceName",
            Some(plugin.marketplace_name.clone().into()),
        ),
        ("source", Some(plugin.source.clone())),
        ("description", text(plugin.description.as_ref())),
        ("version", text(plugin.version.as_ref())),
        ("installCount", plugin.install_count.map(JsValue::Number)),
    ])
}
