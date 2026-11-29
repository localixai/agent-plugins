//! Ported from `src/settings/managed/login-keys.ts` at sha256:f27604d0b982, held to its vectors.
//!
//! Which managed source supplies the login keys (managed-settings.md, "Which managed source supplies
//! login keys"; settings-reference.md, `managedSourcesBehavior`). Under either setting the keys come
//! from the machine's own policy: "the MDM policy or managed settings file, whichever is the
//! higher-ranked one carrying a policy key", ahead of remote settings. When that policy sets any
//! policy key, the file below it contributes no login key, even under `"merge"`.

use serde::Deserialize;

use crate::js::{JsObject, JsValue, property_order};
use crate::settings::layers::{PolicyLayer, PolicyScope};

/// The login keys.
pub const LOGIN_KEYS: [&str; 4] = [
    "forceLoginOrgUUID",
    "forceLoginMethod",
    "forceLoginGatewayUrl",
    "gatewayInternalNetworks",
];

/// The `forceLoginMethod` values the first-party sign-in takes; `"gateway"` is a gateway sign-in key.
const FIRST_PARTY_METHODS: [&str; 2] = ["claudeai", "console"];

/// What remote settings may add where the machine's policy omits the key: the organization and the
/// first-party methods. "Claude Code doesn't use a value in remote settings for the gateway sign-in."
fn remote_fills(key: &str, value: &JsValue) -> bool {
    match key {
        "forceLoginOrgUUID" => true,
        "forceLoginMethod" => value
            .as_str()
            .is_some_and(|method| FIRST_PARTY_METHODS.contains(&method)),
        _ => false,
    }
}

/// A member of a settings object that is set (not `undefined`).
fn member<'a>(settings: &'a JsValue, key: &str) -> Option<&'a JsValue> {
    settings.get(key).filter(|value| !value.is_undefined())
}

/// The login keys in force: the machine's policy wins, remote settings fill the first-party keys it omits.
#[must_use]
pub fn login_keys_of(machine: &JsValue, remote: &JsValue) -> JsValue {
    let mut entries = JsObject::new();
    for key in LOGIN_KEYS {
        if let Some(from_machine) = member(machine, key) {
            entries.insert(key.to_owned(), from_machine.clone());
        } else if let Some(from_remote) = member(remote, key)
            && remote_fills(key, from_remote)
        {
            entries.insert(key.to_owned(), from_remote.clone());
        }
    }
    JsValue::Object(entries)
}

/// The settings without any login key.
#[must_use]
pub fn without_login_keys(settings: &JsValue) -> JsValue {
    JsValue::Object(
        settings
            .as_object()
            .map(|members| {
                members
                    .iter()
                    .filter(|(name, _)| !LOGIN_KEYS.contains(&name.as_str()))
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect()
            })
            .unwrap_or_default(),
    )
}

/// `/login` refuses every new cloud gateway sign-in on the machine while the highest managed source on
/// it carries `gatewayInternalNetworks` with a value that cannot be read (managed-settings.md, "Keys
/// that fail closed"): no value says that, so the managed layer records the key as invalid.
#[must_use]
pub fn gateway_sign_in_refused(layer: &PolicyLayer) -> bool {
    layer
        .invalid
        .as_ref()
        .is_some_and(|invalid| invalid.iter().any(|name| name == "gatewayInternalNetworks"))
}

/// What the managed tier's layer reads of the highest machine source.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct MachineKeys {
    /// The keys it carried unreadable.
    pub invalid: Vec<String>,
}

/// The managed tier as a layer: the login keys the highest machine source carried unreadable are
/// recorded as invalid (`PolicyLayer.invalid`), since only that source supplies them.
#[must_use]
pub fn managed_layer(settings: JsValue, machine: Option<&MachineKeys>) -> PolicyLayer {
    let invalid: Vec<String> = machine
        .map(|machine| machine.invalid.as_slice())
        .unwrap_or_default()
        .iter()
        .filter(|name| LOGIN_KEYS.contains(&name.as_str()))
        .cloned()
        .collect();
    PolicyLayer {
        scope: PolicyScope::Managed,
        settings,
        invalid: if invalid.is_empty() {
            None
        } else {
            Some(invalid)
        },
    }
}

/// The sign-in requirement `enforceAnthropicSignIn` (spec §14.2.8; 2.1.329 and later; the SDK's
/// `Settings` does not declare it yet, so it is read by name). "The client reads the key from a
/// managed settings file, where it applies even beneath server-managed settings; on a machine that
/// also has an MDM policy, from that policy. It ignores the key in server-managed settings, in HKCU
/// and in a `policyHelper`'s output." Judgment (spec/judgments.md): the machine source is the one
/// that supplies the login keys, the highest MDM policy or managed file carrying a policy key, and a
/// value that is not a Boolean is not read.
const SIGN_IN_KEY: &str = "enforceAnthropicSignIn";

/// `settings` with the sign-in requirement taken from `value` alone (a Boolean), any other copy dropped.
#[must_use]
pub fn with_sign_in_requirement(settings: &JsValue, value: &JsValue) -> JsValue {
    let mut rest: JsObject = settings
        .as_object()
        .map(|members| {
            property_order(members)
                .into_iter()
                .filter(|(name, _)| name.as_str() != SIGN_IN_KEY)
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default();
    if value.is_boolean() {
        rest.insert(SIGN_IN_KEY.to_owned(), value.clone());
    }
    JsValue::Object(rest)
}

/// The sign-in requirement a document carries, as `withSignInRequirement` takes it.
#[must_use]
pub fn sign_in_requirement_of(settings: &JsValue) -> JsValue {
    settings.get(SIGN_IN_KEY).cloned().unwrap_or_default()
}

crate::registry::exports! {
    "settings/managed/login-keys" {
        "loginKeysOf" => ok |machine: JsValue, remote: JsValue| login_keys_of(&machine, &remote);
        "withoutLoginKeys" => ok |settings: JsValue| without_login_keys(&settings);
        "gatewaySignInRefused" => ok |layer: PolicyLayer| gateway_sign_in_refused(&layer);
        "managedLayer" => ok |settings: JsValue, machine: Option<MachineKeys>| managed_layer(settings, machine.as_ref());
        "withSignInRequirement" => ok |settings: JsValue, value: JsValue| with_sign_in_requirement(&settings, &value);
        "signInRequirementOf" => ok |settings: JsValue| sign_in_requirement_of(&settings);
    }
}
