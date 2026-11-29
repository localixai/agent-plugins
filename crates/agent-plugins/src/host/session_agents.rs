//! Ported from `src/host/session-agents.ts` at sha256:ac41d30444d6, held to its vectors.
//!
//! A session's subagents (sub-agents.md, "Choose the subagent scope"): the built-ins, the `--agents`
//! flag, the managed, project, personal and added `.claude/agents/` folders and the plugins'
//! `agents/`, resolved by priority. The plugins' agents are read from the state's catalogs here and
//! kept in it (`HostState::plugin_agents`), so a catalog read copies none of them; each names its
//! plugin by the `pluginId` of its source. Each read is given what the state does not hold
//! (`CatalogSources`): the folders' agents, the built-ins the environment switches on, the flag's
//! records and the deny rules.

use serde::Deserialize;

use super::state::HostState;
use crate::agents::catalog::resolve::{AgentCatalog, AgentSources, resolve_agents};
use crate::agents::catalog::scan::ScannedAgent;
use crate::agents::catalog::types::{CatalogAgent, catalog_agent_of};
use crate::format::agent_record::AgentRecord;
use crate::rules::types::PermissionRule;

/// The plugins' agents of one host generation, each under its plugin's id, built once for it.
pub fn plugin_agents(state: &HostState) -> &[CatalogAgent] {
    state.plugin_agents.get_or_init(|| {
        state
            .active
            .iter()
            .flat_map(|plugin| {
                let id = plugin.id();
                plugin
                    .catalog
                    .agents
                    .iter()
                    .map(move |record| catalog_agent_of(record, Some(id)))
            })
            .collect()
    })
}

/// What one catalog read brings that the state does not hold: the built-ins this run has, the
/// flag's records, the folders' agents the policy lets load, and the deny rules in force.
#[derive(Debug, Deserialize)]
pub struct CatalogSources {
    /// The built-ins.
    pub builtin: Vec<CatalogAgent>,
    /// The `--agents` flag's records.
    pub flag: Vec<AgentRecord>,
    /// The folders' agents.
    pub scanned: Vec<ScannedAgent>,
    /// The permission rules of the run.
    #[serde(default)]
    pub denied: Option<Vec<PermissionRule>>,
}

/// Every subagent of the session as of the last read, one definition per name (`resolveAgents`).
///
/// # Errors
///
/// What `resolveAgents` throws.
pub fn agent_catalog(state: &HostState, sources: CatalogSources) -> Result<AgentCatalog, String> {
    let CatalogSources {
        builtin,
        flag,
        scanned,
        denied,
    } = sources;
    resolve_agents(&AgentSources {
        builtin: Some(builtin),
        flag: Some(
            flag.iter()
                .map(|record| catalog_agent_of(record, None))
                .collect(),
        ),
        scanned: Some(scanned),
        plugin: Some(plugin_agents(state).to_vec()),
        denied,
    })
}
