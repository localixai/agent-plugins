//! The modules of `src/skills/` with exports, in module path order.

use super::super::Module;

/// The modules of `src/skills/` with exports.
pub(super) const SKILLS: &[Module] = &[
    crate::skills::arguments::EXPORTS,
    crate::skills::bare_repository::EXPORTS,
    crate::skills::command_entries::EXPORTS,
    crate::skills::execution::EXPORTS,
    crate::skills::expand_policy::EXPORTS,
    crate::skills::file_references::EXPORTS,
    crate::skills::folder_line::EXPORTS,
    crate::skills::hook_limits::EXPORTS,
    crate::skills::invocation::EXPORTS,
    crate::skills::lifecycle::EXPORTS,
    crate::skills::listing::EXPORTS,
    crate::skills::lookup::EXPORTS,
    crate::skills::mention::EXPORTS,
    crate::skills::path_gate::EXPORTS,
    crate::skills::portable::EXPORTS,
    crate::skills::scan::file_location::EXPORTS,
    crate::skills::scan::head::EXPORTS,
    crate::skills::scan::locations::EXPORTS,
    crate::skills::scan::names::EXPORTS,
    crate::skills::shell_arguments::EXPORTS,
    crate::skills::shell_refusal::EXPORTS,
    crate::skills::shell_result::EXPORTS,
    crate::skills::shell_scan::EXPORTS,
    crate::skills::skill_rule::EXPORTS,
    crate::skills::substitute::EXPORTS,
    crate::skills::visibility::EXPORTS,
];
