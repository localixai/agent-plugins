//! Ported from `src/loading/repository-limits.ts` at sha256:205db8c03aff, held to its vectors.
//!
//! The component limits of a repository plugin (plugins/loading.md, "Trust check and component
//! limits for repository plugins"). They apply to a plugin already read by `loadPlugin`, which
//! stays as it is: `repositoryLoadInput` withholds what the limits forbid before the load,
//! `limitRepositoryPlugin` trims and annotates what came back. Components that run code are
//! restricted:
//!
//! - MCP servers it declares go through the same per-server approval as a project `.mcp.json`;
//! - MCP servers declared as an MCP bundle, a `.mcpb` or `.dxt` file, or from a file outside the
//!   plugin directory are skipped ("Declare them inline or in a `.mcp.json` inside the plugin
//!   directory");
//! - background monitors do not load.

use std::sync::Arc;

use serde::Serialize;

use super::load_plugin::{LoadPluginInput, load_plugin};
use super::plugin_model::{LoadedPlugin, Plugin};
use super::repository_messages::{BUNDLES_NOT_LOADED, MONITORS_NOT_LOADED};
use super::repository_trust::{RepositoryOrigin, is_repository_supplied};
use crate::format::issues::{PluginIssue, warning};
use crate::format::layout::{COMPONENT_KINDS, ComponentKind};
use crate::format::mcp_bundles::BundleOpener;
use crate::ports::mcp_bundle::{McpBundle, McpBundleReader, McpBundleSource};
use crate::ports::{BoxFuture, PortFailure, Signal};

/// A plugin after the limits of its kind, what they said and the servers that wait for approval.
#[derive(Clone, Debug)]
pub struct Limited {
    /// The plugin.
    pub plugin: Plugin,
    /// What the limits said.
    pub issues: Vec<PluginIssue>,
    /// Servers that go through the per-server approval of a project `.mcp.json`, by name.
    pub approvals: Vec<String>,
}

/// The limit of one component kind over a plugin; a kind the docs do not limit returns it as it is.
pub type ComponentLimit = fn(Plugin) -> Limited;

const fn unrestricted(plugin: Plugin) -> Limited {
    Limited {
        plugin,
        issues: Vec::new(),
        approvals: Vec::new(),
    }
}

fn no_monitors(plugin: Plugin) -> Limited {
    if plugin.monitors.is_empty() {
        return unrestricted(plugin);
    }
    Limited {
        plugin: Plugin {
            monitors: Vec::new(),
            ..plugin
        },
        issues: vec![warning("monitors", MONITORS_NOT_LOADED)],
        approvals: Vec::new(),
    }
}

fn server_approval(plugin: Plugin) -> Limited {
    let approvals = plugin.mcp_servers.keys().cloned().collect();
    Limited {
        plugin,
        issues: Vec::new(),
        approvals,
    }
}

/// One limit per component kind, matched over the layout's kinds so a new kind must say what a
/// repository may do with it. Judgment (spec/judgments.md): the docs limit only the three above, so
/// every other kind loads as it does elsewhere.
#[must_use]
pub const fn component_limit(kind: ComponentKind) -> ComponentLimit {
    match kind {
        ComponentKind::McpServers => server_approval,
        ComponentKind::Monitors => no_monitors,
        ComponentKind::Manifest
        | ComponentKind::Skills
        | ComponentKind::Commands
        | ComponentKind::Agents
        | ComponentKind::Hooks
        | ComponentKind::LspServers
        | ComponentKind::OutputStyles
        | ComponentKind::Workflows
        | ComponentKind::Themes
        | ComponentKind::Bin
        | ComponentKind::Settings => unrestricted,
    }
}

/// A bundle reader that opens nothing: a repository plugin's bundles are skipped, with the reason.
struct RefusingBundles;

impl McpBundleReader for RefusingBundles {
    fn open<'a>(
        &'a self,
        _source: &'a McpBundleSource,
        _cache_dir: &'a str,
        _signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<Result<McpBundle, PortFailure>>> {
        Box::pin(async {
            Some(Err(PortFailure {
                failure: "repository-plugin".to_owned(),
                message: BUNDLES_NOT_LOADED.to_owned(),
            }))
        })
    }
}

/// The input to load a plugin of that origin with: a repository plugin never gets the host's bundle
/// reader, so a bundle is skipped and says why. A path outside the plugin directory is refused by
/// `loadPlugin` already (`<component> path escapes plugin directory`).
#[must_use]
pub fn repository_load_input(input: LoadPluginInput, origin: RepositoryOrigin) -> LoadPluginInput {
    if !is_repository_supplied(origin) {
        return input;
    }
    LoadPluginInput {
        bundles: Some(BundleOpener(Arc::new(RefusingBundles))),
        ..input
    }
}

/// A load with the limits applied: the servers that wait for approval beside it.
#[derive(Clone, Debug, Serialize)]
pub struct RepositoryLoaded {
    /// What the load gave, trimmed.
    #[serde(flatten)]
    pub loaded: LoadedPlugin,
    /// Servers that go through the per-server approval of a project `.mcp.json`, by name.
    pub approvals: Vec<String>,
}

/// Applies every component kind's limit to a loaded plugin. A plugin that did not load stays as it is.
#[must_use]
pub fn limit_repository_plugin(loaded: LoadedPlugin, origin: RepositoryOrigin) -> RepositoryLoaded {
    let Some(mut plugin) = loaded
        .plugin
        .clone()
        .filter(|_| is_repository_supplied(origin))
    else {
        return RepositoryLoaded {
            loaded,
            approvals: Vec::new(),
        };
    };
    let mut issues = loaded.issues;
    let mut approvals = Vec::new();
    for kind in COMPONENT_KINDS {
        let limited = component_limit(kind)(plugin);
        plugin = limited.plugin;
        issues.extend(limited.issues);
        approvals.extend(limited.approvals);
    }
    RepositoryLoaded {
        loaded: LoadedPlugin {
            plugin: Some(plugin),
            issues,
            debug: None,
            notes: None,
        },
        approvals,
    }
}

/// `loadPlugin` for a plugin of that origin, limits applied.
///
/// # Errors
///
/// When a port fails, as `loadPlugin` does.
pub async fn load_repository_plugin(
    input: LoadPluginInput,
    origin: RepositoryOrigin,
) -> Result<RepositoryLoaded, PortFailure> {
    let loaded = load_plugin(repository_load_input(input, origin)).await?;
    Ok(limit_repository_plugin(loaded, origin))
}

crate::registry::exports! {
    "loading/repository-limits" {
        "limitRepositoryPlugin" => ok |loaded: LoadedPlugin, origin: RepositoryOrigin| limit_repository_plugin(loaded, origin);
    }
}
