//! Ported from `src/settings/managed/helper-settings.ts` at sha256:63653b716236, held to its vectors.
//!
//! The managed tier after a policy helper emitted `managedSettings` (settings-reference.md, "Write
//! the helper output"). The composition is taken as an object and comes back with the members
//! this replaces.

use crate::js::value::to_js_value;
use crate::js::{JsObject, JsValue};
use crate::settings::layers::{PolicyLayer, PolicyScope};
use crate::settings::managed::compose::without;
use crate::settings::managed::cross_source::{CrossSourceInput, with_cross_source_keys};
use crate::settings::managed::login_keys::{sign_in_requirement_of, with_sign_in_requirement};

/// The managed tier after a policy helper emitted `managedSettings` (settings-reference.md, "Write
/// the helper output"): "that object becomes the only managed settings source for the run", the
/// cross-source keys read from it alone, and parent settings are never merged.
#[must_use]
pub fn with_helper_settings(composition: JsObject, helper_output: &JsValue) -> JsObject {
    // `forceRemoteSettingsRefresh` "has its own startup rule" that runs before the helper and reads
    // the admin sources, so the helper's copy takes no part (`composition.forceRemoteRefresh`).
    let emitted = without(helper_output, |name| name == "forceRemoteSettingsRefresh");
    let input = CrossSourceInput {
        admins: vec![emitted.clone()],
        on_machine: vec![true],
        merging: false,
    };
    // `enforceAnthropicSignIn` is still read from the MDM policy or file, never from the helper.
    let before = composition
        .get("layer")
        .and_then(|layer| layer.get("settings"))
        .map(sign_in_requirement_of)
        .unwrap_or_default();
    let settings =
        with_sign_in_requirement(&with_cross_source_keys(&input, emitted.clone()), &before);
    let layer = PolicyLayer {
        scope: PolicyScope::Managed,
        settings,
        invalid: None,
    };
    let mut next = composition;
    let set = |next: &mut JsObject, key: &str, value: JsValue| {
        next.insert(key.to_owned(), value);
    };
    set(&mut next, "layer", to_js_value(&layer).unwrap_or_default());
    set(&mut next, "used", JsValue::Array(Vec::new()));
    set(&mut next, "skipped", JsValue::Array(Vec::new()));
    set(
        &mut next,
        "settingSources",
        JsValue::from("Enterprise managed settings (helper)"),
    );
    next.shift_remove("skippedSources");
    set(&mut next, "hasManagedSettings", JsValue::Bool(true));
    set(&mut next, "parentMerge", JsValue::Bool(false));
    set(&mut next, "admins", JsValue::Array(vec![emitted]));
    next
}

crate::registry::exports! {
    "settings/managed/helper-settings" {
        "withHelperSettings" => ok |composition: JsObject, helper_output: JsValue|
            with_helper_settings(composition, &helper_output);
    }
}
