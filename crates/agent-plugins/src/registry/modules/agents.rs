//! The modules of `src/agents/` with exports, in module path order.

use super::super::Module;

/// The modules of `src/agents/` with exports.
pub(super) const AGENTS: &[Module] = &[
    crate::agents::builtin_model::EXPORTS,
    crate::agents::catalog::builtin::EXPORTS,
    crate::agents::catalog::invoke::EXPORTS,
    crate::agents::catalog::resolve::EXPORTS,
    crate::agents::catalog::scopes::EXPORTS,
    crate::agents::catalog::spawn::EXPORTS,
    crate::agents::catalog::types::EXPORTS,
    crate::agents::handback_denial::EXPORTS,
    crate::agents::hooks::EXPORTS,
    crate::agents::launch::EXPORTS,
    crate::agents::launch_model::EXPORTS,
    crate::agents::mcp_scope::EXPORTS,
    crate::agents::memory::EXPORTS,
    crate::agents::model_choice::EXPORTS,
    crate::agents::model_value::EXPORTS,
    crate::agents::permission_baseline::EXPORTS,
    crate::agents::permission_mode::EXPORTS,
    crate::agents::prompt_surface::EXPORTS,
    crate::agents::subagent_permission::EXPORTS,
    crate::agents::task_list::EXPORTS,
    crate::agents::teammate::EXPORTS,
    crate::agents::tool_filters::EXPORTS,
    crate::agents::tool_list::EXPORTS,
    crate::agents::tool_resolution::EXPORTS,
    crate::agents::workflow::args::EXPORTS,
    crate::agents::workflow::attempts::EXPORTS,
    crate::agents::workflow::limits::EXPORTS,
    crate::agents::workflow::relaunch::EXPORTS,
    crate::agents::workflow::replay::EXPORTS,
    crate::agents::workflow::saved::EXPORTS,
    crate::agents::workflow::structured_output::EXPORTS,
    crate::agents::workflow::usage_limit::EXPORTS,
];
