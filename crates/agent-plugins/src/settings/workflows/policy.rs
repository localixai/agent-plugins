//! Ported from `src/settings/workflows/policy.ts` at sha256:0f2a44fbf5f0, held to its vectors.
//!
//! The workflow keys of the settings as one object over a view (docs/API.md, "Settings").

use std::sync::Arc;

use super::enablement::{WorkflowsContext, WorkflowsDecision, workflows_decision};
use super::keyword::{KeywordVerdict, PromptInput, keyword_trigger};
use super::size::{WorkflowSizeContext, WorkflowSizeDecision, workflow_size};
use crate::settings::view::PolicyView;

/// What the host tells the workflow keys besides the layers: one record both read (`plan` is
/// each one's).
#[derive(Clone, Debug)]
pub struct WorkflowPolicyContext {
    /// The enablement's facts.
    pub workflows: WorkflowsContext,
    /// The size guideline's facts.
    pub size: WorkflowSizeContext,
}

/// The workflow policy.
pub struct WorkflowSettingsPolicy {
    /// The view.
    pub view: Arc<dyn PolicyView>,
    /// What the host told the workflow keys.
    pub context: WorkflowPolicyContext,
    /// Whether dynamic workflows are on, and why.
    pub enablement: WorkflowsDecision,
    /// They are on.
    pub workflows_enabled: bool,
}

impl WorkflowSettingsPolicy {
    /// Whether dynamic workflows are on, and why.
    #[must_use]
    pub fn enablement(&self) -> WorkflowsDecision {
        self.enablement.clone()
    }

    /// Whether a prompt's keyword starts a workflow.
    pub fn keyword(&self, prompt: &PromptInput) -> KeywordVerdict {
        keyword_trigger(&*self.view, &self.context.workflows, prompt)
    }

    /// The size guideline.
    pub fn size(&self) -> WorkflowSizeDecision {
        workflow_size(&*self.view, &self.context.size)
    }
}

/// The policy over `view`.
pub fn create_workflow_settings_policy(
    view: Arc<dyn PolicyView>,
    context: WorkflowPolicyContext,
) -> WorkflowSettingsPolicy {
    let enablement = workflows_decision(&*view, &context.workflows);
    WorkflowSettingsPolicy {
        workflows_enabled: enablement.enabled,
        enablement,
        view,
        context,
    }
}
