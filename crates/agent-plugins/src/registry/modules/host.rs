//! The modules of `src/host/` with exports, in module path order.

use super::super::Module;

/// The modules of `src/host/` with exports.
pub(super) const HOST: &[Module] = &[
    crate::host::catalog::EXPORTS,
    crate::host::core_skills::EXPORTS,
    crate::host::core_view::EXPORTS,
    crate::host::plugin_dependencies::EXPORTS,
    crate::host::plugin_set::EXPORTS,
    crate::host::sdk_output::EXPORTS,
    crate::host::session_core::EXPORTS,
    crate::host::session_permission_updates::EXPORTS,
    crate::host::session_skill_catalog::EXPORTS,
    crate::host::session_skill_entries::EXPORTS,
    crate::host::session_skill_expand::EXPORTS,
    crate::host::session_skill_readers::EXPORTS,
    crate::host::turn::EXPORTS,
];
