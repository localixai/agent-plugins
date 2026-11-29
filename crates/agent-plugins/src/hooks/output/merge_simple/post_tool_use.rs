//! Part of the port of `src/hooks/output/merge-simple.ts`: merging `PostToolUse`'s answers.

use crate::format::issues::{PluginIssue, warning};
use crate::hooks::input::fact_read::fact_of;
use crate::hooks::output::classifier_note::classifier_note;
use crate::hooks::output::fields::specific_of;
use crate::hooks::output::merge_rules::{MergedRule, Read};
use crate::hooks::output::tool_output::{check_tool_output, is_mcp_tool_name, with_kept_fields};
use crate::js::value::to_js_value;
use crate::js::{JsObject, JsValue};

pub(super) struct Rewrite {
    /// The index of the read it is of.
    pub(super) read: usize,
    pub(super) value: JsValue,
    pub(super) accepted: bool,
}

/// `updatedToolOutput` of a hook, or for an MCP tool its `updatedMCPToolOutput` ("Replaces the
/// output for MCP tools only. Prefer `updatedToolOutput`"). A built-in tool's value that does not
/// match its output shape is "ignored and the original output is used"; an MCP tool's is passed
/// through.
pub(super) fn rewrite_of(
    index: usize,
    read: &Read,
    specific: &JsObject,
    tool_name: &str,
) -> (Option<Rewrite>, Option<PluginIssue>) {
    let mcp = is_mcp_tool_name(tool_name);
    // A JSON `null` is a value: only `undefined` is "not returned".
    let defined = |key: &str| {
        specific
            .get(key)
            .filter(|value| !value.is_undefined())
            .cloned()
    };
    let own = defined("updatedToolOutput");
    let value = if own.is_none() && mcp {
        defined("updatedMCPToolOutput")
    } else {
        own
    };
    let Some(value) = value else {
        return (None, None);
    };
    let rewrite = |accepted: bool, value: JsValue| Rewrite {
        read: index,
        value,
        accepted,
    };
    if mcp {
        return (Some(rewrite(true, value)), None);
    }
    let checked = check_tool_output(tool_name, &value);
    if checked.accepted {
        return (Some(rewrite(true, value)), None);
    }
    let issue = warning(
        &format!("hooks.PostToolUse.{}.updatedToolOutput", read.handler.id),
        &format!(
            "does not match the {tool_name} output shape and is ignored ({})",
            checked.message.unwrap_or_default()
        ),
    );
    (Some(rewrite(false, value)), Some(issue))
}

/// `PostToolUse` (hooks.md, "PostToolUse decision control" and "Annotate a result for the auto
/// mode classifier"): the last accepted rewrite wins (spec/judgments.md); a classifier note is
/// dropped when its own rewrite is rejected or replaced by another hook's, and kept when it has no
/// rewrite.
#[must_use]
pub fn merge_post_tool_use(reads: &[Read], facts: &JsValue) -> MergedRule {
    let name = fact_of(facts, "tool_name")
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let (rewrites, issues): (Vec<Option<Rewrite>>, Vec<Option<PluginIssue>>) = reads
        .iter()
        .enumerate()
        .map(|(index, read)| {
            specific_of("PostToolUse", read.specific.as_ref())
                .and_then(JsValue::as_object)
                .map_or((None, None), |specific| {
                    rewrite_of(index, read, specific, &name)
                })
        })
        .unzip();
    let rewrites: Vec<Rewrite> = rewrites.into_iter().flatten().collect();
    let issues: Vec<PluginIssue> = issues.into_iter().flatten().collect();
    let winner = rewrites.iter().rfind(|rewrite| rewrite.accepted);
    let original = fact_of(facts, "tool_response");
    // A note is dropped with its own rewrite when that is rejected or replaced, and kept otherwise.
    let kept: Vec<&Read> = reads
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            rewrites
                .iter()
                .find(|rewrite| rewrite.read == *index)
                .is_none_or(|own| own.accepted && winner.is_some_and(|won| won.read == own.read))
        })
        .map(|(_, read)| read)
        .collect();
    let note = classifier_note(&name, &kept);
    let mut effects = JsObject::new();
    if let Some(winner) = winner {
        effects.insert(
            "updatedToolOutput".to_owned(),
            with_kept_fields(&name, &winner.value, &original),
        );
    }
    if let Some(note) = note {
        effects.insert("classifierContext".to_owned(), JsValue::from(note.text));
        effects.insert(
            "classifierTrust".to_owned(),
            to_js_value(&note.trust).unwrap_or_default(),
        );
    }
    MergedRule {
        effects,
        issues,
        block: None,
    }
}
