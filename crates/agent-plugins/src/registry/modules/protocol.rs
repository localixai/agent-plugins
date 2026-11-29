//! The modules of `src/protocol/` with exports, in module path order.

use super::super::Module;

/// The modules of `src/protocol/` with exports.
pub(super) const PROTOCOL: &[Module] = &[
    crate::protocol::effort::EXPORTS,
    crate::protocol::exit_reasons::EXPORTS,
    crate::protocol::hook_config::EXPORTS,
    crate::protocol::hook_events::EXPORTS,
    crate::protocol::is_record::EXPORTS,
    crate::protocol::mods_api_names::EXPORTS,
    crate::protocol::mods_events::EXPORTS,
    crate::protocol::mods_limits::EXPORTS,
    crate::protocol::mods_settings::EXPORTS,
    crate::protocol::mods_tiers::EXPORTS,
    crate::protocol::mods_ui_names::EXPORTS,
    crate::protocol::permission_modes::EXPORTS,
    crate::protocol::settings_keys::EXPORTS,
    crate::protocol::tool_names::EXPORTS,
];
