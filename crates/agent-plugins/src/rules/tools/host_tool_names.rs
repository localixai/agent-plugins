//! Ported from `src/rules/tools/host-tool-names.ts` at sha256:ab122b8dd006, held to its vectors.
//!
//! How a host's tool names correspond to Claude Code's, stated once by the host. The docs name
//! only Claude Code's tools, so the kit reads every tool name in those terms: what a subagent's
//! `tools` and `disallowedTools` match, what a hook's `matcher` and `tool_name` see, what a
//! permission rule and a mod's `tool.call` matcher match. Judgment (spec/judgments.md).

use std::sync::Arc;

use indexmap::IndexMap;
use serde::Deserialize;

use crate::js::JsValue;
use crate::ports::BoxFuture;

/// A host tool's Claude Code tool, or tools.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum ToClaude {
    /// One tool.
    One(String),
    /// Several, or none.
    Many(Vec<String>),
}

fn list_of(to: ToClaude) -> Vec<String> {
    match to {
        ToClaude::One(name) => vec![name],
        ToClaude::Many(names) => names,
    }
}

/// The Claude Code name of one call, when it depends on the input (`callName`).
pub type CallName =
    Arc<dyn Fn(String, JsValue) -> BoxFuture<'static, Option<String>> + Send + Sync>;

/// What the host states (`HostToolNames`). Read from JSON it holds the data members alone.
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostToolNames {
    /// A host tool name and the Claude Code tool, or tools, it stands for: a built-in
    /// (`write_file` to `Write`, `task` to `Agent`, so `Agent(type)` reads it), an MCP tool in
    /// `mcp__<server>__<tool>` form, or a list when one host tool does the work of several
    /// (`Search` to `['Grep', 'Glob']`). A name left out, or given an empty list, is the same on
    /// both sides.
    #[serde(default)]
    pub to_claude: Option<IndexMap<String, ToClaude>>,
    /// The Claude Code name of one call, when it depends on the input (`Search` with a `pattern`
    /// is `Grep`, with only a glob `Glob`). Read only when it answers one of the names the tool
    /// lists; otherwise, and without it, a call carries the first name listed.
    #[serde(skip)]
    pub call_name: Option<CallName>,
    /// Claude Code tools the host has no tool for: never granted (the restored `Glob`/`Grep`).
    #[serde(default)]
    pub missing: Option<Vec<String>>,
}

impl std::fmt::Debug for HostToolNames {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HostToolNames")
            .field("to_claude", &self.to_claude)
            .field("missing", &self.missing)
            .finish_non_exhaustive()
    }
}

/// A `HostToolNames` read both ways.
pub struct ToolNames {
    to_claude: IndexMap<String, Vec<String>>,
    missing: Vec<String>,
    call_name: Option<CallName>,
}

impl std::fmt::Debug for ToolNames {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ToolNames")
            .field("to_claude", &self.to_claude)
            .field("missing", &self.missing)
            .finish_non_exhaustive()
    }
}

impl ToolNames {
    /// Every Claude Code name a host tool stands for, in the host's order; the name itself when
    /// unmapped.
    #[must_use]
    pub fn claude_names(&self, host: &str) -> Vec<String> {
        self.to_claude
            .get(host)
            .cloned()
            .unwrap_or_else(|| vec![host.to_owned()])
    }

    fn mapped_to(&self, claude: &str) -> Vec<String> {
        self.to_claude
            .iter()
            .filter(|(_, to)| to.iter().any(|name| name == claude))
            .map(|(host, _)| host.clone())
            .collect()
    }

    /// An unmapped Claude Code name is the host tool of that name, unless the host lacks it or
    /// that host name stands for another Claude Code tool.
    fn same(&self, claude: &str) -> Vec<String> {
        if self.missing.iter().any(|name| name == claude) || self.to_claude.contains_key(claude) {
            Vec::new()
        } else {
            vec![claude.to_owned()]
        }
    }

    /// The host tools that stand for a Claude Code tool; empty when the host has none.
    #[must_use]
    pub fn host_names(&self, claude: &str) -> Vec<String> {
        let mapped = self.mapped_to(claude);
        if mapped.is_empty() {
            self.same(claude)
        } else {
            mapped
        }
    }

    /// The Claude Code name of a call of a host tool: `callName` over `input`, else the first
    /// listed.
    pub async fn claude_name(&self, host: &str, input: JsValue) -> String {
        let listed = self.claude_names(host);
        let answer = match &self.call_name {
            Some(call_name) => call_name(host.to_owned(), input).await,
            None => None,
        };
        match answer {
            Some(answer) if listed.contains(&answer) => answer,
            _ => listed.into_iter().next().unwrap_or_else(|| host.to_owned()),
        }
    }

    /// Whether the host has a tool for this Claude Code name.
    #[must_use]
    pub fn has(&self, claude: &str) -> bool {
        !self.host_names(claude).is_empty()
    }
}

/// The mapping both ways; `None` is the host whose tools are Claude Code's.
#[must_use]
pub fn tool_names_of(names: Option<HostToolNames>) -> ToolNames {
    let names = names.unwrap_or_default();
    let to_claude = names
        .to_claude
        .unwrap_or_default()
        .into_iter()
        .map(|(host, to)| (host, list_of(to)))
        .filter(|(_, to)| !to.is_empty())
        .collect();
    ToolNames {
        to_claude,
        missing: names.missing.unwrap_or_default(),
        call_name: names.call_name,
    }
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::{HostToolNames, ToClaude, tool_names_of};
    use crate::js::JsValue;
    use crate::ports::now;

    #[test]
    fn a_mapped_name_is_read_both_ways_and_a_missing_one_never_granted() {
        let to_claude: IndexMap<String, ToClaude> = [
            (
                "Search".to_owned(),
                ToClaude::Many(vec!["Grep".to_owned(), "Glob".to_owned()]),
            ),
            ("write_file".to_owned(), ToClaude::One("Write".to_owned())),
        ]
        .into_iter()
        .collect();
        let names = tool_names_of(Some(HostToolNames {
            to_claude: Some(to_claude),
            call_name: None,
            missing: Some(vec!["Read".to_owned()]),
        }));
        assert_eq!(names.host_names("Glob"), vec!["Search"]);
        assert!(!names.has("Read"));
        assert!(names.has("Bash"));
        assert_eq!(
            now(names.claude_name("Search", JsValue::Undefined)).as_deref(),
            Some("Grep")
        );
    }
}
