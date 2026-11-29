//! The modules of `src/convert/` with exports, in module path order.

use super::super::Module;

/// The modules of `src/convert/` with exports.
pub(super) const CONVERT: &[Module] = &[
    crate::convert::adapters::registration::EXPORTS,
    crate::convert::judge::EXPORTS,
    crate::convert::notes::EXPORTS,
    crate::convert::placeholders::EXPORTS,
    crate::convert::profiles::EXPORTS,
    crate::convert::skill_body::EXPORTS,
    crate::convert::to_claude_code::hooks::EXPORTS,
    crate::convert::to_claude_code::index::EXPORTS,
    crate::convert::to_claude_code::manifest::EXPORTS,
    crate::convert::to_claude_code::mcp::EXPORTS,
    crate::convert::to_claude_code::skills::EXPORTS,
    crate::convert::to_core::components::EXPORTS,
    crate::convert::to_core::hook_matchers::EXPORTS,
    crate::convert::to_core::hooks::EXPORTS,
    crate::convert::to_core::index::EXPORTS,
    crate::convert::to_core::manifest::EXPORTS,
    crate::convert::to_core::mcp::EXPORTS,
    crate::convert::to_core::skills::EXPORTS,
    crate::convert::types::EXPORTS,
];
