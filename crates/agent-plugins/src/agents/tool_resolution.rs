//! Ported from `src/agents/tool-resolution.ts` at sha256:9c92e69a1f97, held to its vectors.
//!
//! The tools a subagent gets, from the definition's `tools` and `disallowedTools`, the pool the
//! main conversation offers and how the run starts.
//!
//! The resolution reads `pool.names` only both ways, never its `callName`.

use serde::{Deserialize, Serialize};

use super::tool_filters::{SubagentKind, SubagentRun};
use super::tool_list::{ToolEntry, parse_tool_entry, tool_entry_matches};
use crate::rules::tools::host_tool_names::{HostToolNames, ToolNames, tool_names_of};
use crate::rules::types::PermissionBehavior;

mod groups;
use groups::{
    HANDBACK, WEB_FETCH, available_to, dedupe, entries_of, pool_names, refuse,
    restored_search_tools, spawn_types_of, with_web_fetch_rule,
};

/// One MCP tool of the pool: `name` is the callable name, `mcp__<server>__<tool>`.
#[derive(Clone, Debug, Deserialize)]
pub struct PoolMcpTool {
    /// The server.
    pub server: String,
    /// The callable name.
    pub name: String,
}

/// The tools the main conversation offers: what a subagent inherits from (a host passes it).
#[derive(Clone, Debug, Deserialize)]
pub struct ToolPool {
    /// The built-in tools.
    pub builtin: Vec<String>,
    /// The MCP tools.
    pub mcp: Vec<PoolMcpTool>,
    /// How the names above correspond to Claude Code's, when the host's tools carry other names:
    /// the definition's entries match the Claude Code names, the outcome names the host's tools.
    /// Absent, the names are Claude Code's.
    #[serde(default)]
    pub names: Option<HostToolNames>,
}

/// An agent as far as its tools go: the two frontmatter fields of the SDK's `AgentDefinition`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentToolFields {
    /// `tools`.
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    /// `disallowedTools`.
    #[serde(default)]
    pub disallowed_tools: Option<Vec<String>>,
    /// The agent's name.
    pub name: String,
}

/// errors.md, "Agent would be spawned with zero tools": the entries, by what went wrong.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolRefusal {
    /// The message.
    pub message: String,
    /// The entry matches no tool name, usually a typo.
    pub unrecognized: Vec<String>,
    /// A real tool that subagents cannot use (a background subagent keeps fewer).
    pub not_available_to_subagents: Vec<String>,
    /// Valid, but no tool in the session matches it (no such MCP server, `Agent` at the depth
    /// limit).
    pub matched_no_tools: Vec<String>,
}

/// `any` or `none`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpawnWord {
    /// Any type.
    Any,
    /// None (without the tool).
    None,
}

/// What the `Agent` tool may spawn: a list of types, any type, or none (without the tool).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SpawnTypes {
    /// `any` or `none`.
    Word(SpawnWord),
    /// A list of types.
    Types(Vec<String>),
}

/// The tools, or the refusal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum ToolsOutcome {
    /// The tools.
    Granted {
        /// Always true.
        ok: bool,
        /// The tools.
        tools: Vec<String>,
        /// The subagent types the `Agent` tool may spawn; `none` without the tool.
        #[serde(rename = "spawnTypes")]
        spawn_types: SpawnTypes,
    },
    /// The refusal.
    Refused {
        /// Always false.
        ok: bool,
        /// Why.
        refusal: ToolRefusal,
    },
}

/// The tools a subagent could be given: the pool with the restored search tools, filtered;
/// `matchable` adds the handback the host grants.
fn candidates_of(
    agent: &AgentToolFields,
    pool: &ToolPool,
    run: SubagentRun,
    names: &ToolNames,
) -> (Vec<String>, Vec<String>) {
    let restored = restored_search_tools(entries_of(agent).as_deref(), names);
    let keeps_web_fetch = run.teammate != Some(true) && names.has(WEB_FETCH);
    let builtin = with_web_fetch_rule(
        &dedupe(pool.builtin.iter().cloned().chain(restored)),
        run,
        keeps_web_fetch,
    );
    let with_restored = ToolPool {
        builtin,
        mcp: pool.mcp.clone(),
        names: pool.names.clone(),
    };
    let available = available_to(&with_restored, run);
    // The host grants `SubagentHandback` (`SubagentRun.handback`), so an entry naming it matches.
    let mut matchable = available.clone();
    if run.handback == Some(true) {
        matchable.push(HANDBACK.to_owned());
    }
    (available, matchable)
}

fn resolve_subagent(
    agent: &AgentToolFields,
    pool: &ToolPool,
    run: SubagentRun,
    names: &ToolNames,
) -> ToolsOutcome {
    let (available, matchable) = candidates_of(agent, pool, run, names);
    let denied: Vec<ToolEntry> = agent
        .disallowed_tools
        .iter()
        .flatten()
        .map(|tool| parse_tool_entry(tool))
        .collect();
    // A host tool that stands for several Claude Code tools goes with any of its names: the grant is
    // the host's tool, so a denied `Grep` takes the `Search` that also globs (judgment).
    let siblings = |tool: &str| {
        let others = names.host_names(tool).into_iter();
        let mut all = vec![tool.to_owned()];
        all.extend(others.flat_map(|host| names.claude_names(&host)));
        all
    };
    let is_denied = |tool: &str| {
        siblings(tool).iter().any(|name| {
            denied
                .iter()
                .any(|entry| tool_entry_matches(entry, name, PermissionBehavior::Deny))
        })
    };
    let entries = entries_of(agent);
    // What each entry names in the pool, before `disallowedTools` takes its share away: a tool in
    // both fields is removed, and an entry it emptied still matched (so it never refuses).
    let matched: Vec<Vec<String>> = entries
        .iter()
        .flatten()
        .map(|entry| {
            let matches =
                |tool: &&String| tool_entry_matches(entry, tool, PermissionBehavior::Allow);
            matchable.iter().filter(matches).cloned().collect()
        })
        .collect();
    if !matched.is_empty() && matched.iter().all(Vec::is_empty) {
        return refuse(agent, agent.tools.as_deref().unwrap_or_default(), pool, run);
    }
    let listed = if entries.is_none() {
        available
    } else {
        matched.concat()
    };
    let tools: Vec<String> = dedupe(listed)
        .into_iter()
        .filter(|tool| !is_denied(tool))
        .collect();
    let granted = if run.handback == Some(true) {
        dedupe(tools.iter().cloned().chain([HANDBACK.to_owned()]))
    } else {
        tools.clone()
    };
    let spawn_types = spawn_types_of(entries.as_deref(), &tools, run);
    ToolsOutcome::Granted {
        ok: true,
        tools: granted,
        spawn_types,
    }
}

/// A fork has its parent conversation's exact pool: no definition narrows it, nothing is refused.
/// Where the `web-fetch` agent reads web pages it has no `WebFetch`, as the main conversation has
/// none.
fn resolve_fork(_agent: &AgentToolFields, pool: &ToolPool, run: SubagentRun) -> ToolsOutcome {
    let tools = pool_names(&ToolPool {
        builtin: with_web_fetch_rule(&pool.builtin, run, false),
        mcp: pool.mcp.clone(),
        names: pool.names.clone(),
    });
    let spawns = tools.iter().any(|tool| tool == "Agent") && !run.at_depth_limit;
    let word = if spawns {
        SpawnWord::Any
    } else {
        SpawnWord::None
    };
    ToolsOutcome::Granted {
        ok: true,
        tools,
        spawn_types: SpawnTypes::Word(word),
    }
}

/// The pool in Claude Code's names.
fn claude_pool(pool: &ToolPool, names: &ToolNames) -> ToolPool {
    let builtin = dedupe(
        pool.builtin
            .iter()
            .flat_map(|tool| names.claude_names(tool)),
    );
    let mcp = pool.mcp.iter().flat_map(|tool| {
        let server = tool.server.clone();
        names
            .claude_names(&tool.name)
            .into_iter()
            .map(move |name| PoolMcpTool {
                server: server.clone(),
                name,
            })
    });
    ToolPool {
        builtin,
        mcp: mcp.collect(),
        names: None,
    }
}

/// The tools a subagent gets (sub-agents.md, "Available tools" and "Restrict which tools a subagent
/// can use"; tools-reference.md, "Agent tool behavior"), or the refusal Claude Code gives when the
/// `tools` list resolves to nothing (errors.md). Pure over the definition's two fields, the pool the
/// host offers and how the run starts. With `pool.names`, the tools are the host's names for them.
#[must_use]
pub fn resolve_subagent_tools(
    agent: &AgentToolFields,
    pool: &ToolPool,
    run: SubagentRun,
) -> ToolsOutcome {
    let names = tool_names_of(pool.names.clone());
    let claude = claude_pool(pool, &names);
    let outcome = match run.kind {
        SubagentKind::Subagent => resolve_subagent(agent, &claude, run, &names),
        SubagentKind::Fork => resolve_fork(agent, &claude, run),
    };
    match outcome {
        ToolsOutcome::Granted {
            ok,
            tools,
            spawn_types,
        } => ToolsOutcome::Granted {
            ok,
            tools: dedupe(tools.iter().flat_map(|tool| names.host_names(tool))),
            spawn_types,
        },
        refused @ ToolsOutcome::Refused { .. } => refused,
    }
}

crate::registry::exports! {
    "agents/tool-resolution" {
        "resolveSubagentTools" => ok |agent: AgentToolFields, pool: ToolPool, run: SubagentRun|
            resolve_subagent_tools(&agent, &pool, run);
    }
}
