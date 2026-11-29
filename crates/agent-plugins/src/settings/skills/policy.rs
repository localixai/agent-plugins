//! Ported from `src/settings/skills/policy.ts` at sha256:1d91168225c1, held to its vectors.
//!
//! The skill keys of the settings as one object over a view (docs/API.md, "Settings").

use std::sync::Arc;

use indexmap::IndexMap;
use serde::Deserialize;

use super::bundled::{BundledSkillsDecision, bundled_skills};
use super::overrides::{SkillSubject, SkillVisibility, skill_visibility};
use super::shell::{ShellOrigin, ShellVerdict, shell_verdict};
use super::sync_skills::sync_skills_decision;
use crate::settings::managed::parent::{ParentSettingsContext, effective_view};
use crate::settings::plugins::sync_plugins::SyncDecision;
use crate::settings::view::PolicyView;

/// What the host tells the skill policy besides the layers.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillPolicyContext {
    /// The parent-settings facts.
    #[serde(flatten)]
    pub parent: ParentSettingsContext,
    /// The host's environment as data (`CLAUDE_CODE_DISABLE_BUNDLED_SKILLS`); the kit reads no
    /// `process.env`.
    pub env: IndexMap<String, Option<String>>,
}

/// The skill policy.
pub struct SkillSettingsPolicy {
    /// The view.
    pub view: Arc<dyn PolicyView>,
    /// The view under the parent rules, which the shell verdict reads.
    pub effective: Arc<dyn PolicyView>,
    /// `disableBundledSkills` and its variable.
    pub bundled: BundledSkillsDecision,
    /// The bundled skills are off.
    pub bundled_skills_disabled: bool,
}

impl SkillSettingsPolicy {
    /// What `skillOverrides` does to one skill.
    pub fn visibility(&self, name: &str, subject: &SkillSubject) -> Option<SkillVisibility> {
        skill_visibility(&*self.view, name, subject)
    }

    /// `disableBundledSkills` and its variable.
    #[must_use]
    pub fn bundled(&self) -> BundledSkillsDecision {
        self.bundled.clone()
    }

    /// Whether a skill's inline shell runs.
    pub fn shell(&self, origin: ShellOrigin) -> ShellVerdict {
        shell_verdict(&*self.effective, origin)
    }

    /// The claude.ai skill sync.
    pub fn sync_claude_ai_skills(&self) -> SyncDecision {
        sync_skills_decision(&*self.view)
    }
}

/// `disableSkillShellExecution: true` in the SDK's `managedSettings` takes effect, but parent
/// settings are ignored where an administrator deploys managed settings
/// (claude-apps-gateway.md): the shell verdict reads the view under the parent rules.
pub fn create_skill_settings_policy(
    view: Arc<dyn PolicyView>,
    context: &SkillPolicyContext,
) -> SkillSettingsPolicy {
    let effective = effective_view(Arc::clone(&view), &context.parent);
    let bundled = bundled_skills(&*view, &context.env);
    SkillSettingsPolicy {
        view,
        effective,
        bundled_skills_disabled: bundled.disabled,
        bundled,
    }
}
