//! The modules of `src/foundation/` with exports, in module path order.

use super::super::Module;

/// The modules of `src/foundation/` with exports.
pub(super) const FOUNDATION: &[Module] = &[
    crate::foundation::folder_walk::EXPORTS,
    crate::foundation::json_size::EXPORTS,
    crate::foundation::json_value::EXPORTS,
    crate::foundation::plain_data::EXPORTS,
    crate::foundation::scope_folders::EXPORTS,
];
