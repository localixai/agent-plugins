//! Ported from `src/cli/plugin-list.ts` at sha256:d7753b42f751, held to its vectors.
//!
//! `claude plugin list` (plugins/cli-reference.md, "plugin list" and "JSON output"): the groups of
//! the text listing, the `--json` array with the fields the page names, `--available` and
//! `--data-size`. Pure: the host reads the records, the settings and the data directories and passes
//! them in. The layout of a plugin's text lines is the kit's (spec/judgments.md); the group headings,
//! the empty line and every JSON field are the docs'.

use indexmap::IndexMap;
use serde::Deserialize;

use super::result::Rendered;
use crate::js::{JsObject, JsValue, json_stringify};

mod json;
pub use json::{available_json, installed_json};

/// One installation, as the list shows it. Optional fields "appear only when they apply".
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedPlugin {
    /// `name@marketplace`, `name@inline`, `name@skills-dir` or `name@synced`.
    pub id: String,
    /// The computed version, or the manifest's, or `unknown`.
    pub version: String,
    /// `user`, `project`, `local`, `managed`, `session` or `synced`.
    pub scope: String,
    /// Whether it is enabled.
    pub enabled: bool,
    /// The directory it loads from; absent for a plugin loaded in place, which has `readFromFolder`.
    #[serde(default)]
    pub install_path: Option<String>,
    /// The folder a plugin loaded in place reads from.
    #[serde(default)]
    pub read_from_folder: Option<String>,
    /// Its version in that folder.
    #[serde(default)]
    pub folder_version: Option<String>,
    /// When it was installed.
    #[serde(default)]
    pub installed_at: Option<String>,
    /// When it was last updated.
    #[serde(default)]
    pub last_updated: Option<String>,
    /// The project it is installed for.
    #[serde(default)]
    pub project_path: Option<String>,
    /// Its MCP servers.
    #[serde(default)]
    pub mcp_servers: Option<JsObject>,
    /// Its errors.
    #[serde(default)]
    pub errors: Option<Vec<String>>,
    /// Its notes.
    #[serde(default)]
    pub notes: Option<Vec<String>>,
    /// The errors' details.
    #[serde(default)]
    pub error_details: Option<Vec<JsObject>>,
    /// The notes' details.
    #[serde(default)]
    pub note_details: Option<Vec<JsObject>>,
    /// Only for a plugin that loaded and declares `userConfig`.
    #[serde(default)]
    pub has_user_config: Option<bool>,
    /// Marketplace installs only: the project's shared settings turn it on.
    #[serde(default)]
    pub project_enabled: Option<bool>,
}

/// A plugin a marketplace offers that is not installed.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailablePlugin {
    /// Its id.
    pub plugin_id: String,
    /// Its name.
    pub name: String,
    /// The marketplace's name.
    pub marketplace_name: String,
    /// A string or a source object.
    pub source: JsValue,
    /// Its description.
    #[serde(default)]
    pub description: Option<String>,
    /// Its version.
    #[serde(default)]
    pub version: Option<String>,
    /// How many times it was installed.
    #[serde(default)]
    pub install_count: Option<f64>,
}

/// What measuring a saved data directory found; absent for a missing or empty one:
/// `{ bytes }`, or the text `unreadable`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum DataSize {
    /// The size.
    Measured {
        /// The size in bytes.
        bytes: f64,
    },
    /// `unreadable`.
    Unreadable(String),
}

/// The listing's request.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListRequest {
    /// The installations.
    pub installed: Vec<ListedPlugin>,
    /// The plugins marketplaces offer.
    #[serde(default)]
    pub available: Option<Vec<AvailablePlugin>>,
}

/// `--data-size [plugin]`: `true` for every installed plugin, or one `name@marketplace`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum DataSizeSelector {
    /// `true`.
    Every(bool),
    /// One plugin's id.
    One(String),
}

/// The flags of the listing.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListOptions {
    /// `--json`.
    pub json: bool,
    /// `--available`: "has no effect without `--json`".
    #[serde(default)]
    pub available: Option<bool>,
    /// `--data-size [plugin]`: "has no effect without `--json`".
    #[serde(default)]
    pub data_size: Option<DataSizeSelector>,
    /// What the host measured, by id.
    #[serde(default)]
    pub sizes: Option<IndexMap<String, Option<DataSize>>>,
}

/// How the page's four groups are named and which ids belong to them.
const GROUPS: [(Option<&str>, &str); 4] = [
    (None, "Installed plugins:"),
    (
        Some("inline"),
        "Session-only plugins (--plugin-dir / --plugin-url):",
    ),
    (
        Some("skills-dir"),
        "Skills-directory plugins (.claude/skills/*):",
    ),
    (Some("synced"), "Synced from claude.ai"),
];

const NOTHING: &str = "No plugins installed. Use `claude plugin install` to install a plugin.";

fn suffix_of(id: &str) -> &str {
    id.rfind('@')
        .map_or(id, |at| id.get(at + 1..).unwrap_or(id))
}

fn is_other_suffix(suffix: &str) -> bool {
    GROUPS.iter().any(|group| group.0 == Some(suffix))
}

fn in_group(plugin: &ListedPlugin, suffix: Option<&str>) -> bool {
    match suffix {
        None => !is_other_suffix(suffix_of(&plugin.id)),
        Some(suffix) => suffix_of(&plugin.id) == suffix,
    }
}

fn is_session_only(plugin: &ListedPlugin) -> bool {
    suffix_of(&plugin.id) == "inline"
}

/// J17.9: a session-only plugin shows its path instead of a scope, and `loaded` (oracle 2.1.325).
fn where_line(plugin: &ListedPlugin) -> String {
    if is_session_only(plugin) {
        let path = plugin
            .install_path
            .as_deref()
            .or(plugin.read_from_folder.as_deref())
            .unwrap_or("");
        format!("    Path: {path}")
    } else {
        format!("    Scope: {}", plugin.scope)
    }
}

fn status_of(plugin: &ListedPlugin) -> &'static str {
    if !plugin.enabled {
        return "✘ disabled";
    }
    if is_session_only(plugin) {
        "✔ loaded"
    } else {
        "✔ enabled"
    }
}

fn lines(plugin: &ListedPlugin) -> Vec<String> {
    let mut lines = vec![
        format!("  ❯ {}", plugin.id),
        format!("    Version: {}", plugin.version),
        where_line(plugin),
        format!("    Status: {}", status_of(plugin)),
    ];
    lines.extend(
        plugin
            .errors
            .iter()
            .flatten()
            .map(|message| format!("    Error: {message}")),
    );
    lines.extend(
        plugin
            .notes
            .iter()
            .flatten()
            .map(|message| format!("    Note: {message}")),
    );
    lines
}

/// The text listing, grouped by how each plugin loads; nothing in any group is one line.
#[must_use]
pub fn list_text(installed: &[ListedPlugin]) -> Vec<String> {
    let mut groups = Vec::new();
    for (suffix, heading) in GROUPS {
        let members: Vec<&ListedPlugin> = installed
            .iter()
            .filter(|plugin| in_group(plugin, suffix))
            .collect();
        if !members.is_empty() {
            groups.push(heading.to_owned());
            groups.extend(members.into_iter().flat_map(lines));
        }
    }
    if groups.is_empty() {
        vec![NOTHING.to_owned()]
    } else {
        groups
    }
}

const NOT_INSTALLED: &str = "--data-size names a plugin that is not installed";

/// What `claude plugin list` prints. `--json` is an array with one object per installation, or with
/// `--available` one object holding `installed` and `available`. A `--data-size` plugin with no install
/// record prints its message and exits `1` "instead of printing the list".
#[must_use]
pub fn plan_plugin_list(request: &ListRequest, options: &ListOptions) -> Rendered {
    if let (Some(DataSizeSelector::One(named)), true) = (&options.data_size, options.json)
        && !request.installed.iter().any(|plugin| plugin.id == *named)
    {
        return Rendered {
            stdout: Vec::new(),
            stderr: vec![NOT_INSTALLED.to_owned()],
            exit_code: 1,
        };
    }
    if !options.json {
        return Rendered {
            stdout: list_text(&request.installed),
            stderr: Vec::new(),
            exit_code: 0,
        };
    }
    let installed = JsValue::Array(
        request
            .installed
            .iter()
            .map(|plugin| JsValue::Object(installed_json(plugin, options)))
            .collect(),
    );
    let printed = if options.available == Some(true) {
        let available = request.available.as_deref().unwrap_or_default();
        JsValue::from([
            ("installed", installed),
            (
                "available",
                JsValue::Array(
                    available
                        .iter()
                        .map(|plugin| JsValue::Object(available_json(plugin)))
                        .collect(),
                ),
            ),
        ])
    } else {
        installed
    };
    Rendered {
        stdout: vec![json_stringify(&printed).unwrap_or_default()],
        stderr: Vec::new(),
        exit_code: 0,
    }
}

crate::registry::exports! {
    "cli/plugin-list" {
        "listText" => ok |installed: Vec<ListedPlugin>| list_text(&installed);
        "installedJson" => ok |plugin: ListedPlugin, options: Option<ListOptions>| installed_json(&plugin, &options.unwrap_or(ListOptions { json: true, available: None, data_size: None, sizes: None }));
        "availableJson" => ok |plugin: AvailablePlugin| available_json(&plugin);
        "planPluginList" => ok |request: ListRequest, options: ListOptions| plan_plugin_list(&request, &options);
    }
}
