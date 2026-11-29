//! Ported from `src/host/state.ts` at sha256:efea44276cf4, held to its vectors.
//!
//! What every session of a host shares: the state of one generation of the host, made once per
//! host generation and per session that brings its own settings, plugins or saved values. The
//! crate tells plugins apart by their ids and their place in the list the host gave.

use std::sync::{Arc, OnceLock};

use indexmap::IndexMap;
use serde::Serialize;

use super::catalog::{PluginCatalog, read_catalog};
use super::facts::HostFacts;
use super::plugin_dependencies::{DependencyRuns, with_dependencies};
use super::plugin_set::{
    HostPlugin, PluginRun, distinct_plugins, layered_plugins, with_name_conflicts,
};
use super::session_skill_entries::PluginEntry;
use crate::agents::catalog::types::CatalogAgent;
use crate::format::issues::PluginIssue;
use crate::format::mcpb_manifest::bundle_setting_key;
use crate::js::value::to_js_value;
use crate::js::{JsObject, JsValue};
use crate::loading::resolve::user_config::ResolvedUserConfig;
use crate::settings::customization::policy::{CustomizationPolicy, create_customization_policy};
use crate::settings::hooks::session_gates::{HookSessionGates, hook_session_gates};
use crate::settings::managed::parent::ParentSettingsContext;
use crate::settings::plugins::enabled_plugins::enabled_plugin;
use crate::settings::plugins::plugin_config::plugin_config;
use crate::settings::view::PolicyView;

/// A plugin the host was given, with whether it runs (`HostedPlugin`).
#[derive(Clone, Debug, Serialize)]
pub struct HostedPlugin {
    /// Its id.
    pub id: String,
    /// Its manifest name.
    pub name: String,
    /// Whether it runs.
    pub enabled: bool,
    /// `true` for a core package.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub core: Option<bool>,
}

/// A plugin the host runs: what its components read to, and the options saved for it.
#[derive(Clone, Debug)]
pub struct ActivePlugin {
    /// The plugin as it was given: its id, the core's copy and its place in the host's list.
    pub entry: HostPlugin,
    /// What its Markdown components read to.
    pub catalog: Arc<PluginCatalog>,
    /// Its saved options.
    pub user_config: ResolvedUserConfig,
}

impl ActivePlugin {
    /// The plugin's id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.entry.id
    }

    /// The core package the plugin is the view of, `None` for a Claude Code plugin (`coreOf`).
    #[must_use]
    pub fn core(&self) -> Option<&JsValue> {
        self.entry.plugin.core.as_ref()
    }
}

/// What every session of a host shares: the state of one generation of the host.
pub struct HostState {
    /// The data members of the host's (or the session's) options.
    pub options: HostFacts,
    /// The settings: the host's view.
    pub view: Arc<dyn PolicyView>,
    /// How parent settings are treated: the host's, else no administrator and no merge.
    pub parent: ParentSettingsContext,
    /// `strictPluginOnlyCustomization` over `view` and `parent`, read once for this generation.
    pub customization: CustomizationPolicy,
    /// The hook gates over `view` and `parent`, read once for this generation.
    pub gates: HookSessionGates,
    /// Every plugin the host was given, with whether it runs.
    pub all: Vec<HostedPlugin>,
    /// The plugins that run, in the order given.
    pub active: Vec<ActivePlugin>,
    /// What the readers and the plugin set found.
    pub issues: Vec<JsValue>,
    /// The active plugins' skills and commands, built at their first read (`session_skill_entries`).
    pub skill_entries: OnceLock<Vec<PluginEntry>>,
    /// The active plugins' agents, built at their first read (`session_agents`).
    pub plugin_agents: OnceLock<Vec<CatalogAgent>>,
}

/// What `createHostState` is given: the plugins (the host's, then a session's own over them), the
/// settings view, the parent settings, the saved values and the options' data.
pub struct StateGiven {
    /// The host's plugins and core packages, core packages last.
    pub plugins: Vec<HostPlugin>,
    /// A session's own plugins and core packages, layered over the host's by id.
    pub own: Option<Vec<HostPlugin>>,
    /// The settings view.
    pub view: Arc<dyn PolicyView>,
    /// How parent settings are treated: the host's, else the default (no administrator, no merge).
    pub parent: ParentSettingsContext,
    /// The host's saved `userConfig` values, by plugin id.
    pub user_config: Option<IndexMap<String, JsObject>>,
    /// The options' data members.
    pub facts: HostFacts,
}

/// Whether the host runs the plugin: the value the host gave, else what `enabledPlugins` says;
/// managed settings that turn it off win over both (settings-reference.md, `enabledPlugins`).
fn runs(view: &dyn PolicyView, entry: &HostPlugin) -> bool {
    let default_enabled = entry.manifest("defaultEnabled").and_then(JsValue::as_bool);
    let decision = enabled_plugin(view, &entry.id, default_enabled.unwrap_or(true));
    !decision.blocked_by_managed && entry.enabled.unwrap_or(decision.on)
}

/// `pluginConfigs.<id>.mcpServers` as values under `<server>.<key>`, the form a bundled server reads.
fn server_values(servers: &JsObject) -> JsObject {
    let mut values = JsObject::new();
    for (server, each) in servers {
        if let JsValue::Object(keys) = each {
            for (key, value) in keys {
                values.insert(bundle_setting_key(server, key), value.clone());
            }
        }
    }
    values
}

/// The saved options of a plugin: those of `pluginConfigs` in the settings (a bundled server's under
/// `<server>.<key>`), then the host's own values over them (the host keeps the secure store;
/// docs/API.md, "Variable substitution").
fn user_config_of(
    view: &dyn PolicyView,
    host: Option<&IndexMap<String, JsObject>>,
    entry: &HostPlugin,
) -> (ResolvedUserConfig, Vec<PluginIssue>) {
    let saved = plugin_config(view, &entry.id);
    let mut values = server_values(&saved.mcp_servers);
    values.extend(saved.options);
    if let Some(own) = host.and_then(|all| all.get(&entry.id)) {
        values.extend(own.iter().map(|(key, value)| (key.clone(), value.clone())));
    }
    let declared = match entry.plugin.plugin.get("userConfig") {
        Some(JsValue::Object(declared)) => declared.clone(),
        _ => JsObject::new(),
    };
    (ResolvedUserConfig { declared, values }, saved.issues)
}

/// The catalog of a plugin that runs: known, or read from the plugin's copy (a core package's
/// view holds its own Markdown).
fn catalog_of(entry: &HostPlugin) -> Result<Arc<PluginCatalog>, String> {
    if let Some(known) = entry.plugin.known_catalog() {
        return Ok(known);
    }
    read_catalog(&entry.plugin, &JsValue::Undefined)
}

fn issue_values<T: Serialize>(issues: &[T]) -> impl Iterator<Item = JsValue> + '_ {
    issues.iter().filter_map(|issue| to_js_value(issue).ok())
}

/// The state of one generation of the host (or of a session over it).
///
/// # Errors
///
/// When a plugin's catalog cannot be read (`readCatalog`).
pub fn create_host_state(given: StateGiven) -> Result<HostState, String> {
    let StateGiven {
        mut plugins,
        own,
        view,
        parent,
        user_config,
        facts,
    } = given;
    let base = plugins.len();
    plugins
        .iter_mut()
        .enumerate()
        .for_each(|(at, entry)| entry.given = at);
    let own = own.map(|mut own| {
        own.iter_mut()
            .enumerate()
            .for_each(|(at, entry)| entry.given = base + at);
        own
    });
    let distinct = distinct_plugins(layered_plugins(plugins, own));
    let mut decided = Vec::with_capacity(distinct.kept.len());
    for entry in distinct.kept {
        decided.push(PluginRun {
            enabled: runs(view.as_ref(), &entry),
            entry,
        });
    }
    let named = with_name_conflicts(view.as_ref(), &decided);
    let DependencyRuns {
        runs: states,
        issues: needed,
    } = with_dependencies(named.runs);
    let mut active = Vec::new();
    let mut active_issues = Vec::new();
    for PluginRun { entry, enabled } in &states {
        if !enabled {
            continue;
        }
        let (config, config_issues) = user_config_of(view.as_ref(), user_config.as_ref(), entry);
        let catalog = catalog_of(entry)?;
        active_issues.extend(issue_values(&catalog.issues));
        active_issues.extend(issue_values(&config_issues));
        active.push(ActivePlugin {
            entry: entry.clone(),
            catalog,
            user_config: config,
        });
    }
    let found = issue_values(&distinct.issues).chain(issue_values(&named.issues));
    let issues = found
        .chain(issue_values(&needed))
        .chain(active_issues)
        .collect();
    let state = HostState {
        options: facts,
        customization: create_customization_policy(Arc::clone(&view), &parent),
        gates: hook_session_gates(Arc::clone(&view), &parent),
        view,
        parent,
        all: states
            .iter()
            .map(|run| HostedPlugin {
                id: run.entry.id.clone(),
                name: run.entry.name().to_owned(),
                enabled: run.enabled,
                core: run.entry.plugin.core.is_some().then_some(true),
            })
            .collect(),
        active,
        issues,
        skill_entries: OnceLock::new(),
        plugin_agents: OnceLock::new(),
    };
    Ok(state)
}
