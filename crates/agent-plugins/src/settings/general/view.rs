//! Ported from `src/settings/general/view.ts` at sha256:f4ed6c3648ff, held to its vectors.
//!
//! The policy view, plus every setting of the files as one object. There is one view: the general
//! keys are rows beside the policy keys, so `get`, `winner` and `eachFromHighest` answer for them
//! too, and `merged` is the whole of settings.md, "Settings precedence" and "Lists merge instead of
//! overriding" for a host that wants an object rather than a key.

use indexmap::IndexSet;

use crate::js::{JsObject, JsValue, in_property_order};
use crate::protocol::settings_keys::POLICY_KEYS;
use crate::settings::general::keys::GENERAL_KEYS;
use crate::settings::key_spec::{SPECS, scope_carries};
use crate::settings::layers::PolicyLayer;
use crate::settings::merge::MERGES;
use crate::settings::paths::{SettingsPath, with_value_at};
use crate::settings::view::{LayersView, create_policy_view};

fn is_settings_key(name: &str) -> bool {
    POLICY_KEYS.contains(&name) || GENERAL_KEYS.contains(&name)
}

/// The top-level names any layer carries, first the highest layer's. A key a layer recorded as
/// invalid counts: no value is kept for it, but its floor still applies (`crossSessionInbound`
/// holds messages).
fn names_of(layers: &[PolicyLayer]) -> IndexSet<String> {
    layers
        .iter()
        .flat_map(|layer| {
            let own = layer
                .settings
                .as_object()
                .into_iter()
                .flat_map(|settings| settings.keys());
            own.chain(layer.invalid.iter().flatten())
                .filter(|name| scope_carries(layer.scope, name))
                .cloned()
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A key with no row: the layers that carry it, highest first, merged by the general rule.
fn general_value(layers: &[PolicyLayer], name: &str) -> JsValue {
    let values: Vec<JsValue> = layers
        .iter()
        .filter(|layer| scope_carries(layer.scope, name))
        .filter_map(|layer| layer.settings.get(name))
        .filter(|value| !matches!(value, JsValue::Undefined | JsValue::Null))
        .cloned()
        .collect();
    if values.is_empty() {
        JsValue::Undefined
    } else {
        (MERGES.deep_merge.combine)(&values)
    }
}

fn merged_of(view: &LayersView) -> JsValue {
    let layers = view.ordered();
    let entries: JsObject = names_of(layers)
        .into_iter()
        .map(|name| {
            let value = if is_settings_key(&name) {
                view.value(&name)
            } else {
                general_value(layers, &name)
            };
            (name, value)
        })
        .filter(|(_, value)| !value.is_undefined())
        .collect();
    // `Object.fromEntries` defines own properties, so a JSON-parsed `__proto__` name stays a name.
    let combined = JsValue::Object(in_property_order(entries));
    // A key inside a block has a rule of its own: the block's merge must not carry a value that rule refused.
    GENERAL_KEYS.iter().fold(combined, |settings, key| {
        match SPECS.get(key).and_then(|spec| spec.path) {
            None => settings,
            Some(path) => {
                let names = SettingsPath::Names(path.iter().map(|&name| name.to_owned()).collect());
                with_value_at(&settings, &names, &view.value(key))
            }
        }
    })
}

/// The general view: the policy view, plus every setting of the files as one object.
#[derive(Debug)]
pub struct GeneralView {
    /// The policy view: `get`, `winner` and `eachFromHighest` answer for the general keys too.
    pub view: LayersView,
}

impl GeneralView {
    /// Every setting of the files as one object.
    #[must_use]
    pub fn merged(&self) -> JsValue {
        merged_of(&self.view)
    }
}

/// The general view over `layers`.
#[must_use]
pub fn create_general_view(layers: &[JsValue]) -> GeneralView {
    GeneralView {
        view: create_policy_view(layers),
    }
}
