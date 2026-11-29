//! Layer 4: the settings (`src/settings/` in the npm package): how the layers combine, and the
//! decision each area of them makes. A module taking a `PolicyView` or an `Environment` is ported
//! over the traits of [`view`] and `ports::environment`, which answer at once.

pub mod add_dir_layer;
pub mod broken_file;
pub mod canonical;
pub mod channels;
pub mod context;
pub mod customization;
pub mod env;
pub mod general;
pub mod hooks;
pub mod host_switches;
pub mod key_spec;
pub mod layers;
pub mod locations;
pub mod managed;
pub mod marketplaces;
pub mod mcp;
pub mod merge;
pub mod paths;
pub mod permissions;
pub mod plugins;
pub mod read_layer;
pub mod repair;
pub mod resolve;
pub mod skills;
pub mod sources;
pub mod value_spec;
pub mod view;
pub mod workflows;

use serde::{Serialize, Serializer};

use crate::js::JsValue;

/// A member the TypeScript types `T | undefined` and always writes (`{ by: undefined }`): `None`
/// is written as `undefined`, as the vectors tag it, never as `null` and never left out.
///
/// # Errors
///
/// What the serializer refuses.
pub fn undefined_if_none<T: Serialize, S: Serializer>(
    value: &Option<T>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => value.serialize(serializer),
        None => JsValue::Undefined.serialize(serializer),
    }
}
