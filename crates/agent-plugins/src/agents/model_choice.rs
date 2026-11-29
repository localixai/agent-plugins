//! Ported from `src/agents/model-choice.ts` at sha256:3247cec47630, held to its vectors.
//!
//! What a `model` value is, who may write which kind, and what happens to a value the organization's
//! `availableModels` allowlist blocks (sub-agents.md, "Choose a model"). The order of the sources is
//! `resolveSubagentModel`'s; this file holds the rest of the section. Resolving an alias to a version
//! and reading the allowlist are the host's: it passes what the allowlist permits.

use serde::{Deserialize, Serialize};

use super::model_value::{ModelValueKind, is_model_alias, model_value_kind};
use crate::js::trim;

/// Who writes a `model` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Writer {
    /// A definition's frontmatter.
    Frontmatter,
    /// An Agent tool call.
    Invocation,
}

/// Which forms each writer may use: "Claude can't pass a full model ID or `inherit` on that call".
const fn accepts(writer: Writer) -> &'static [ModelValueKind] {
    match writer {
        Writer::Frontmatter => &[
            ModelValueKind::Alias,
            ModelValueKind::FullId,
            ModelValueKind::Inherit,
        ],
        Writer::Invocation => &[ModelValueKind::Alias],
    }
}

/// Whether the `model` field of a definition, or the `model` parameter of an Agent call, may hold the value.
#[must_use]
pub fn model_value_accepted(writer: Writer, value: &str) -> bool {
    accepts(writer).contains(&model_value_kind(value))
}

/// What the organization's `availableModels` allowlist says, as the host evaluates it.
pub trait ModelAllowlist {
    /// The model may be used.
    fn permits(&self, model: &str) -> bool;
    /// The newest version of a family the allowlist permits (the substitution rules of `/model`), or `undefined`.
    fn newest_permitted(&self, family: &str) -> Option<String>;
}

/// What was asked for, when it was replaced: the interactive warning "naming the requested model
/// and the model the subagent runs on".
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Replaced {
    /// What was asked for.
    pub requested: String,
    /// What runs.
    pub running: String,
}

/// The model to run, and what it replaced.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CheckedModel {
    /// The model to run.
    pub model: String,
    /// What was asked for, when it was replaced.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced: Option<Replaced>,
}

/// What the allowlist check is given.
#[derive(Clone, Copy)]
pub struct ModelCheckInput<'a> {
    /// The model the order of `resolveSubagentModel` chose (an alias or a full ID).
    pub chosen: &'a str,
    /// `CLAUDE_CODE_SUBAGENT_MODEL`, tried first when the chosen value is blocked.
    pub env_model: Option<&'a str>,
    /// The inherited model: the main conversation's, or the spawning subagent's for a nested subagent.
    pub inherited: &'a str,
    /// Absent: no allowlist, nothing is blocked.
    pub allowlist: Option<&'a dyn ModelAllowlist>,
    /// A nested subagent: a replacement is not reported, as only a top-level subagent warns (§5.8.4).
    pub nested: Option<bool>,
    /// The agent type. The built-in `web-fetch` is not checked (§5.8.4): when the allowlist leaves its
    /// model out it runs on the starting conversation's model (`inherited`), without a warning (§5.12.4).
    pub agent: Option<&'a str>,
}

/// The built-ins §5.8.4 leaves out of the check.
const UNCHECKED_AGENTS: [&str; 1] = ["web-fetch"];

/// A blocked family alias runs on the newest version of its family the allowlist permits.
fn family_version(value: &str, allowlist: &dyn ModelAllowlist) -> Option<String> {
    let text = trim(value);
    if is_model_alias(Some(text)) {
        allowlist.newest_permitted(text)
    } else {
        None
    }
}

/// The value itself when permitted, else its family's newest permitted version, else nothing.
fn permitted(value: &str, allowlist: &dyn ModelAllowlist) -> Option<String> {
    if allowlist.permits(value) {
        return Some(value.to_owned());
    }
    family_version(value, allowlist)
}

fn usable(env_model: Option<&str>) -> Option<&str> {
    let text = trim(env_model?);
    (!text.is_empty() && text != "inherit").then_some(text)
}

/// Applies the allowlist to the model a subagent was about to run on. A blocked family alias such as
/// `opus` becomes the newest version of that family the allowlist permits; "for any other blocked
/// value ... or when the allowlist permits no version of the family" the subagent runs on the
/// inherited model, "If you set `CLAUDE_CODE_SUBAGENT_MODEL`, Claude Code tries that model first,
/// under these same rules" (§5.8.4). The inherited model is never checked: it is what the session
/// already runs. `replaced` is the warning of a top-level subagent; a nested one gives none.
#[must_use]
pub fn check_against_allowlist(input: &ModelCheckInput<'_>) -> CheckedModel {
    let (chosen, env_model, inherited) = (input.chosen, input.env_model, input.inherited);
    let Some(allowlist) = input.allowlist else {
        return CheckedModel {
            model: chosen.to_owned(),
            replaced: None,
        };
    };
    if input
        .agent
        .is_some_and(|agent| UNCHECKED_AGENTS.contains(&agent))
    {
        let model = if allowlist.permits(chosen) {
            chosen
        } else {
            inherited
        };
        return CheckedModel {
            model: model.to_owned(),
            replaced: None,
        };
    }
    let direct = permitted(chosen, allowlist);
    let via_env = usable(env_model);
    let fallback = match via_env {
        None => None,
        Some(via_env) => permitted(via_env, allowlist),
    };
    let running = direct.or(fallback).unwrap_or_else(|| inherited.to_owned());
    if running == chosen || input.nested == Some(true) {
        CheckedModel {
            model: running,
            replaced: None,
        }
    } else {
        CheckedModel {
            model: running.clone(),
            replaced: Some(Replaced {
                requested: chosen.to_owned(),
                running,
            }),
        }
    }
}

crate::registry::exports! {
    "agents/model-choice" {
        "modelValueAccepted" => ok |writer: Writer, value: String| model_value_accepted(writer, &value);
    }
}
