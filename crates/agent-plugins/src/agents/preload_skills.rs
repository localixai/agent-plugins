//! Ported from `src/agents/preload-skills.ts` at sha256:2f15b64ac1c7, held to its vectors.
//!
//! The skills a subagent preloads into its context at startup (sub-agents.md, "Preload skills into
//! subagents"). The kit plans; loading skill content and building the system prompt are the host's.

use serde::{Deserialize, Serialize};

/// sub-agents.md, "Preload skills into subagents": "up to the first 32 distinct names".
const PRELOAD_LIMIT: usize = 32;

/// What the host knows about its skills; narrow so the skills package need not be imported.
pub trait SkillCatalog {
    /// The skill exists and is enabled (a missing one and one the organization disabled are alike).
    fn has(&self, name: &str) -> bool;
    /// Claude can invoke it: not `disable-model-invocation: true` ("the same set of skills").
    fn is_model_invocable(&self, name: &str) -> bool;
}

/// Why a listed skill is not injected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SkillSkipReason {
    /// No such skill, or it is disabled.
    Missing,
    /// `disable-model-invocation: true`.
    NotModelInvocable,
    /// Past the first 32 distinct names.
    BeyondLimit,
}

/// A listed skill that is not injected, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SkippedSkill {
    /// Its name.
    pub name: String,
    /// Why.
    pub reason: SkillSkipReason,
}

/// The skills a subagent preloads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PreloadPlan {
    /// The skills whose full content is injected at startup, in the list's order.
    pub load: Vec<String>,
    /// Listed skills that are not injected; Claude Code "skips it and logs a warning".
    pub skipped: Vec<SkippedSkill>,
}

/// The skills a subagent preloads from its `skills` field. Only the first 32 distinct names count:
/// a name past them is skipped, and so is a listed name that is missing or not model-invocable (that
/// one still uses up its place among the 32, as the docs count names "in the list"). A repeated name
/// is read once and not reported (judgment). Which skills the subagent may invoke through the Skill
/// tool is the `tools` field's, not this one's.
#[must_use]
pub fn plan_preloaded_skills(
    names: Option<&[String]>,
    catalog: &(impl SkillCatalog + ?Sized),
) -> PreloadPlan {
    let mut distinct: Vec<&String> = Vec::new();
    for name in names.unwrap_or_default() {
        if !distinct.contains(&name) {
            distinct.push(name);
        }
    }
    let mut load = Vec::new();
    let mut skipped = Vec::new();
    for (index, name) in distinct.into_iter().enumerate() {
        let skip = |reason| SkippedSkill {
            name: name.clone(),
            reason,
        };
        if index >= PRELOAD_LIMIT {
            skipped.push(skip(SkillSkipReason::BeyondLimit));
        } else if !catalog.has(name) {
            skipped.push(skip(SkillSkipReason::Missing));
        } else if !catalog.is_model_invocable(name) {
            skipped.push(skip(SkillSkipReason::NotModelInvocable));
        } else {
            load.push(name.clone());
        }
    }
    PreloadPlan { load, skipped }
}
