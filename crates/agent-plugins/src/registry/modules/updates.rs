//! The modules of `src/updates/` with exports, in module path order.

use super::super::Module;

/// The modules of `src/updates/` with exports.
pub(super) const UPDATES: &[Module] = &[
    crate::updates::auto_update_pass::EXPORTS,
    crate::updates::auto_update_precedence::EXPORTS,
    crate::updates::auto_update_skips::EXPORTS,
    crate::updates::claude_code_version_policy::EXPORTS,
    crate::updates::command_source_rerun::EXPORTS,
    crate::updates::private_marketplace::EXPORTS,
    crate::updates::refresh_before_install::EXPORTS,
    crate::updates::update_targets::EXPORTS,
];
