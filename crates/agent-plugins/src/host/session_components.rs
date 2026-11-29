//! Ported from `src/host/session-components.ts` at sha256:47579a34aa52, held to its vectors.
//!
//! The components of the current state's plugins, resolved at each call against the view's ports:
//! the state is read when the call is made, so a plugin an update added or dropped is the one
//! resolved. Each plugin's scope is built here from the state (its id, its saved options, the
//! host's `windows` and `shellPaths`); the turn's `Locations` and `Environment` are the host's
//! ports, given per call. The agents listed come from the agent catalog (`session_agents`).

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::core_servers::{CorePlace, CoreResolvedServer, CoreServersOf, core_servers};
use super::state::{ActivePlugin, HostState};
use crate::agents::catalog::types::{CatalogAgent, CatalogSource};
use crate::format::agent_record::AgentExtras;
use crate::format::issues::PluginIssue;
use crate::js::{JsValue, promise_all, string_of};
use crate::loading::resolve::content::substitute_content;
use crate::loading::resolve::lsp::ResolvedLspServer;
use crate::loading::resolve::mcp::ResolvedMcpServer;
use crate::loading::resolve::monitor::ResolvedMonitor;
use crate::loading::resolve::processes::{
    PluginProcesses, ResolvedKind, resolve_lsp_servers, resolve_mcp_servers, resolve_monitors,
};
use crate::loading::resolve::substitute::scope::{ShellPaths, SubstitutionScope};
use crate::ports::BoxFuture;
use crate::ports::environment::Environment;
use crate::ports::locations::Locations;

/// What one kind of component resolved to over every plugin, joined in the order the host gave them.
#[derive(Debug, Serialize)]
pub struct Resolved<T> {
    /// What starts.
    pub resolved: Vec<T>,
    /// The issues.
    pub issues: Vec<PluginIssue>,
}

/// One resolution per plugin, in the order the host was given, joined.
async fn per_plugin<'a, T: Send + 'a>(
    state: &'a HostState,
    each: impl Fn(&'a ActivePlugin) -> BoxFuture<'a, Resolved<T>>,
) -> Resolved<T> {
    let pieces = promise_all(state.active.iter().map(each).collect()).await;
    let mut joined = Resolved {
        resolved: Vec::new(),
        issues: Vec::new(),
    };
    for piece in pieces {
        joined.resolved.extend(piece.resolved);
        joined.issues.extend(piece.issues);
    }
    joined
}

/// A plugin's substitution scope (`scopeOf`): its id and saved options, the host's path flavour.
fn scope_of<'a>(
    state: &HostState,
    plugin: &ActivePlugin,
    place: &CorePlace<'a>,
) -> SubstitutionScope<&'a dyn Locations, &'a dyn Environment> {
    SubstitutionScope {
        plugin_id: plugin.id().to_owned(),
        locations: place.locations,
        environment: place.environment,
        user_config: plugin.user_config.clone(),
        windows: state.options.windows.unwrap_or(false),
        extra: None,
        extra_paths: None,
        shell_paths: ShellPaths::deserialize(state.options.shell_paths.clone()).ok(),
        signal: place.signal.cloned(),
    }
}

/// The parts of the plugin the processes read, as the host gave it.
fn processes_of(plugin: &ActivePlugin) -> PluginProcesses {
    PluginProcesses::deserialize(plugin.entry.plugin.plugin.clone()).unwrap_or_default()
}

fn piece<R, T>(done: ResolvedKind<R>, list_of: impl FnOnce(R) -> Vec<T>) -> Resolved<T> {
    Resolved {
        resolved: list_of(done.resolved),
        issues: done.issues,
    }
}

/// A server of a Claude Code plugin or of a core package.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum SessionServer {
    /// A Claude Code plugin's, by its `.mcp.json`.
    Plugin(ResolvedMcpServer),
    /// A core package's, by its `mcp.json`.
    Core(CoreResolvedServer),
}

/// A plugin's servers: a Claude Code plugin's by its `.mcp.json`, a core package's by its `mcp.json`.
pub async fn mcp_servers(state: &HostState, place: &CorePlace<'_>) -> Resolved<SessionServer> {
    per_plugin(state, |plugin| {
        Box::pin(async move {
            if let Some(core) = plugin.core() {
                let core = CoreServersOf::deserialize(core.clone()).unwrap_or(CoreServersOf {
                    mcp_servers: IndexMap::new(),
                });
                let done = core_servers(plugin.id(), &core, place).await;
                return Resolved {
                    resolved: done.resolved.into_iter().map(SessionServer::Core).collect(),
                    issues: done.issues,
                };
            }
            let scope = scope_of(state, plugin, place);
            let done = resolve_mcp_servers(&processes_of(plugin), &scope).await;
            piece(done, |servers| {
                servers.into_values().map(SessionServer::Plugin).collect()
            })
        })
    })
    .await
}

/// Every plugin's language servers.
pub async fn lsp_servers(state: &HostState, place: &CorePlace<'_>) -> Resolved<ResolvedLspServer> {
    per_plugin(state, |plugin| {
        Box::pin(async move {
            let scope = scope_of(state, plugin, place);
            let done = resolve_lsp_servers(&processes_of(plugin), &scope).await;
            piece(done, |servers| servers.into_values().collect())
        })
    })
    .await
}

/// Every plugin's monitors.
pub async fn monitors(state: &HostState, place: &CorePlace<'_>) -> Resolved<ResolvedMonitor> {
    per_plugin(state, |plugin| {
        Box::pin(async move {
            let scope = scope_of(state, plugin, place);
            let done = resolve_monitors(&processes_of(plugin), &scope).await;
            piece(done, |found| found)
        })
    })
    .await
}

/// A subagent as a host registers it: the official definition under the name a call uses.
#[derive(Debug, Serialize)]
pub struct SessionAgent {
    name: String,
    definition: JsValue,
    extras: AgentExtras,
    source: CatalogSource,
}

/// A plugin agent's prompt has its `${...}` references resolved; any other agent's is left as
/// written. Its plugin is found by the `pluginId` of its source.
async fn session_agent(
    agent: CatalogAgent,
    state: &HostState,
    place: &CorePlace<'_>,
) -> Resolved<SessionAgent> {
    let owner = match &agent.source {
        CatalogSource::Plugin { plugin_id } => {
            state.active.iter().find(|plugin| plugin.id() == plugin_id)
        }
        CatalogSource::Folder { .. } | CatalogSource::Flag | CatalogSource::Builtin => None,
    };
    let written = agent
        .definition
        .get("prompt")
        .map(string_of)
        .unwrap_or_default();
    let (text, issues) = match owner {
        None => (written, Vec::new()),
        Some(plugin) => {
            let named = if agent.own_name.is_empty() {
                &agent.name
            } else {
                &agent.own_name
            };
            let scope = scope_of(state, plugin, place);
            let done = substitute_content(&written, &scope, &format!("agents.{named}")).await;
            (done.text, done.issues)
        }
    };
    let mut definition = agent.definition;
    if let JsValue::Object(fields) = &mut definition {
        fields.insert("prompt".to_owned(), text.into());
    }
    Resolved {
        resolved: vec![SessionAgent {
            name: agent.name,
            definition,
            extras: agent.extras,
            source: agent.source,
        }],
        issues,
    }
}

/// The listed agents, each a plugin agent's prompt resolved against its plugin's scope.
pub async fn session_agents(
    state: &HostState,
    agents: Vec<CatalogAgent>,
    place: &CorePlace<'_>,
) -> Resolved<SessionAgent> {
    let pieces = promise_all(
        agents
            .into_iter()
            .map(|agent| -> BoxFuture<'_, _> { Box::pin(session_agent(agent, state, place)) })
            .collect(),
    )
    .await;
    let mut joined = Resolved {
        resolved: Vec::new(),
        issues: Vec::new(),
    };
    for piece in pieces {
        joined.resolved.extend(piece.resolved);
        joined.issues.extend(piece.issues);
    }
    joined
}
