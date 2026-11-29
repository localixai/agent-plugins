//! Part of the port of `src/agents/tool-resolution.ts`: the tool groups, the refusals, the spawn
//! types and the tools a resolution restores.

use super::{AgentToolFields, SpawnTypes, SpawnWord, ToolPool, ToolRefusal, ToolsOutcome};
use crate::agents::tool_filters::{SubagentRun, removed_from_subagent};
use crate::agents::tool_list::{Spawn, ToolEntry, parse_tool_entry, tool_entry_matches};
use crate::protocol::tool_names::{DOCUMENTED_TOOLS, SDK_ONLY_TOOLS};
use crate::rules::tools::host_tool_names::ToolNames;
use crate::rules::types::PermissionBehavior;
use indexmap::IndexSet;

/// The refusal's groups, in `GROUPS` order: `unrecognized`, `notAvailableToSubagents`,
/// `matchedNoTools`.
pub(super) const GROUP_LABELS: [&str; 3] = [
    "unrecognized",
    "not available to subagents",
    "matched no tools in this session",
];
pub(super) const UNRECOGNIZED: usize = 0;
pub(super) const NOT_AVAILABLE_TO_SUBAGENTS: usize = 1;
pub(super) const MATCHED_NO_TOOLS: usize = 2;

pub(super) fn is_known_tool(name: &str) -> bool {
    DOCUMENTED_TOOLS.contains(&name) || SDK_ONLY_TOOLS.contains(&name) || name == "Agent"
}

pub(super) fn pool_names(pool: &ToolPool) -> Vec<String> {
    let mcp = pool.mcp.iter().map(|tool| tool.name.clone());
    pool.builtin.iter().cloned().chain(mcp).collect()
}

/// The tools "available to subagents": the pool minus the filters. MCP tools are never filtered.
pub(super) fn available_to(pool: &ToolPool, run: SubagentRun) -> Vec<String> {
    let builtin = pool
        .builtin
        .iter()
        .filter(|tool| !removed_from_subagent(tool, &run))
        .cloned();
    builtin
        .chain(pool.mcp.iter().map(|tool| tool.name.clone()))
        .collect()
}

/// Which group of the refusal an entry that matched nothing falls into.
pub(super) fn group_of(entry: &ToolEntry, pool: &ToolPool, run: SubagentRun) -> usize {
    let name = &entry.name;
    // `Agent` and any glob or MCP name are valid shapes: "If you list `Agent`, the message reports it under the next group".
    if entry.spawn.is_some() || name.contains('*') || name.starts_with("mcp__") {
        return MATCHED_NO_TOOLS;
    }
    if !is_known_tool(name) && !pool.builtin.contains(name) {
        return UNRECOGNIZED;
    }
    if removed_from_subagent(name, &run) {
        NOT_AVAILABLE_TO_SUBAGENTS
    } else {
        MATCHED_NO_TOOLS
    }
}

pub(super) fn refuse(
    agent: &AgentToolFields,
    raw: &[String],
    pool: &ToolPool,
    run: SubagentRun,
) -> ToolsOutcome {
    let mut groups: [Vec<String>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for text in raw {
        let group = group_of(&parse_tool_entry(text), pool, run);
        if let Some(list) = groups.get_mut(group) {
            list.push(text.clone());
        }
    }
    let parts: Vec<String> = GROUP_LABELS
        .iter()
        .zip(&groups)
        .filter(|(_, list)| !list.is_empty())
        .map(|(label, list)| format!("{label} [{}]", list.join(", ")))
        .collect();
    let message = format!(
        "Agent '{}' would be spawned with zero tools — refusing. Its tools list resolved to nothing: {}. Fix the agent's tools frontmatter or pass a different subagent_type.",
        agent.name,
        parts.join("; ")
    );
    let [unrecognized, not_available_to_subagents, matched_no_tools] = groups;
    ToolsOutcome::Refused {
        ok: false,
        refusal: ToolRefusal {
            message,
            unrecognized,
            not_available_to_subagents,
            matched_no_tools,
        },
    }
}

/// Which subagent types `Agent` may spawn: a type list in a subagent definition is ignored.
pub(super) fn spawn_types_of(
    entries: Option<&[ToolEntry]>,
    tools: &[String],
    run: SubagentRun,
) -> SpawnTypes {
    if !tools.iter().any(|tool| tool == "Agent") {
        return SpawnTypes::Word(SpawnWord::None);
    }
    let Some(entries) = entries.filter(|_| run.as_main_thread) else {
        return SpawnTypes::Word(SpawnWord::Any);
    };
    let lists: Vec<&Spawn> = entries
        .iter()
        .filter_map(|entry| entry.spawn.as_ref())
        .collect();
    if lists.iter().any(|list| matches!(list, Spawn::Any(_))) {
        return SpawnTypes::Word(SpawnWord::Any);
    }
    let types = lists.into_iter().flat_map(|list| match list {
        Spawn::Types(types) => types.clone(),
        Spawn::Any(_) => Vec::new(),
    });
    SpawnTypes::Types(dedupe(types))
}

pub(super) const HANDBACK: &str = "SubagentHandback";

pub(super) fn dedupe(names: impl IntoIterator<Item = String>) -> Vec<String> {
    names
        .into_iter()
        .collect::<IndexSet<String>>()
        .into_iter()
        .collect()
}

pub(super) const SEARCH_TOOLS: [&str; 2] = ["Glob", "Grep"];

/// tools-reference.md, "Glob tool behavior": "A subagent lists `Glob` or `Grep` in its `tools`
/// field and leaves out `Bash`. The listed tools come back for that subagent", whether or not the
/// session has them. A glob that covers `Bash` counts as listing it.
pub(super) fn restored_search_tools(
    entries: Option<&[ToolEntry]>,
    names: &ToolNames,
) -> Vec<String> {
    let Some(entries) = entries else {
        return Vec::new();
    };
    let lists = |tool: &str| {
        entries
            .iter()
            .any(|entry| tool_entry_matches(entry, tool, PermissionBehavior::Allow))
    };
    // A tool the host has no tool for is not restored (`HostToolNames.missing`).
    if lists("Bash") {
        return Vec::new();
    }
    SEARCH_TOOLS
        .into_iter()
        .filter(|tool| lists(tool) && names.has(tool))
        .map(str::to_owned)
        .collect()
}

pub(super) fn entries_of(agent: &AgentToolFields) -> Option<Vec<ToolEntry>> {
    agent
        .tools
        .as_ref()
        .map(|tools| tools.iter().map(|tool| parse_tool_entry(tool)).collect())
}

pub(super) const WEB_FETCH: &str = "WebFetch";

/// `WebFetch` where the built-in `web-fetch` agent reads web pages (§5.7.1): the main conversation's
/// pool lacks it, a subagent the Agent tool starts gets it back, a teammate or a fork does not.
pub(super) fn with_web_fetch_rule(
    builtin: &[String],
    run: SubagentRun,
    keeps: bool,
) -> Vec<String> {
    if run.web_fetch_agent != Some(true) {
        return builtin.to_vec();
    }
    let mut others: Vec<String> = builtin
        .iter()
        .filter(|tool| *tool != WEB_FETCH)
        .cloned()
        .collect();
    if keeps {
        others.push(WEB_FETCH.to_owned());
    }
    others
}
