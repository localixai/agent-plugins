//! Part of the port of `src/loading/resolve/mcp.ts`: the server key, and the helpers that read a
//! server's fields, refuse it and resolve its parts.

use super::McpResolution;
use crate::format::issues::{PluginIssue, error};
use crate::format::marketplace::ids::plugin_name_of;
use crate::format::mcp_env::missing_variable_message;
use crate::js::JsValue;
use crate::loading::resolve::field_runner::{FieldRunner, Part, merge_unresolved};
use crate::loading::resolve::substitute::Unresolved;
use crate::loading::resolve::surfaces::SubstitutionSurface;
use crate::ports::environment::Environment;
use crate::ports::locations::Locations;
use indexmap::IndexMap;
use std::collections::HashSet;

/// `plugin:<plugin>:<server>` (components.md, "Server names, tool names, and reloads").
#[must_use]
pub fn mcp_server_key(plugin: &str, server: &str) -> String {
    format!("plugin:{plugin}:{server}")
}

/// A plugin identifier `name@marketplace` registers under its name; a bare name is its own.
pub(super) fn plugin_name(id: &str) -> String {
    plugin_name_of(id)
}

pub(super) fn invalid(name: &str, path: &str, why: &str) -> PluginIssue {
    error(
        path,
        &format!("Invalid MCP server config for \"{name}\": {why}"),
    )
}

pub(super) fn refused(issues: Vec<PluginIssue>) -> McpResolution {
    McpResolution {
        resolved: None,
        issues,
        not_configured: None,
    }
}

/// The names of the `${VAR}` references no variable answered, once each, in the order they appear.
pub(super) fn missing_variables(parts: &[Option<&Unresolved>]) -> Vec<String> {
    merge_unresolved(parts.iter().flatten().copied()).variables
}

/// An unset `${VAR}` with no default keeps a plugin's server from starting (plugins/troubleshooting.md,
/// "`Missing environment variables: <names>`": "set those variables in the shell you start Claude Code
/// from"). The per-variable warnings of the fields it names are dropped for the one error. A server of
/// the settings scopes loads with a warning instead (`expandMcpServer`, mcp.md, "Unset variables
/// without a default"). Judgment (spec/judgments.md): names are joined with a comma and a space.
pub(super) fn unless_missing(
    name: &str,
    parts: &[Option<&Unresolved>],
    issues: &[PluginIssue],
) -> Option<Vec<PluginIssue>> {
    let missing = missing_variables(parts);
    if missing.is_empty() {
        return None;
    }
    let dropped: HashSet<String> = missing
        .iter()
        .map(|each| missing_variable_message(each))
        .collect();
    let mut rest: Vec<PluginIssue> = issues
        .iter()
        .filter(|found| !dropped.contains(&found.message))
        .cloned()
        .collect();
    let why = format!("Missing environment variables: {}", missing.join(", "));
    rest.push(invalid(name, &format!("mcpServers.{name}"), &why));
    Some(rest)
}

/// A string member of the config.
pub(super) fn text_of(server: &JsValue, key: &str) -> Option<String> {
    server.get(key).and_then(JsValue::as_str).map(str::to_owned)
}

/// A list member of the config (`args`).
pub(super) fn list_of(server: &JsValue, key: &str) -> Option<Vec<String>> {
    let items = server.get(key)?.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
    )
}

/// A table member of the config (`env`, `headers`).
pub(super) fn table_of(server: &JsValue, key: &str) -> Option<IndexMap<String, String>> {
    let members = server.get(key)?.as_object()?;
    Some(
        members
            .iter()
            .filter_map(|(key, value)| value.as_str().map(|text| (key.clone(), text.to_owned())))
            .collect(),
    )
}

/// `{ ...server, [field]: part.value }` for each part that is there.
pub(super) fn with_fields(server: &JsValue, fields: Vec<(&str, JsValue)>) -> JsValue {
    let mut members = server.as_object().cloned().unwrap_or_default();
    for (field, value) in fields {
        members.insert(field.to_owned(), value);
    }
    JsValue::Object(members)
}

pub(super) fn list_value(values: &[String]) -> JsValue {
    JsValue::Array(values.iter().cloned().map(JsValue::String).collect())
}

pub(super) fn table_value(values: &IndexMap<String, String>) -> JsValue {
    JsValue::Object(
        values
            .iter()
            .map(|(key, value)| (key.clone(), JsValue::String(value.clone())))
            .collect(),
    )
}

pub(super) async fn maybe_list<L: Locations + Clone, E: Environment>(
    run: &FieldRunner<'_, '_, L, E>,
    surface: SubstitutionSurface,
    each: Option<Vec<String>>,
    field: &str,
) -> Option<Part<Vec<String>>> {
    match each {
        Some(each) => Some(run.list(surface, &each, field).await),
        None => None,
    }
}

pub(super) async fn maybe_table<L: Locations + Clone, E: Environment>(
    run: &FieldRunner<'_, '_, L, E>,
    surface: SubstitutionSurface,
    each: Option<IndexMap<String, String>>,
    field: &str,
) -> Option<Part<IndexMap<String, String>>> {
    match each {
        Some(each) => Some(run.table(surface, &each, field).await),
        None => None,
    }
}

pub(super) async fn maybe_one<L: Locations + Clone, E: Environment>(
    run: &FieldRunner<'_, '_, L, E>,
    surface: SubstitutionSurface,
    each: Option<String>,
    field: &str,
) -> Option<Part<String>> {
    match each {
        Some(each) => Some(run.one(surface, &each, field).await),
        None => None,
    }
}

pub(super) fn issues_of<T>(part: Option<&Part<T>>) -> Vec<PluginIssue> {
    part.map(|part| part.issues.clone()).unwrap_or_default()
}
