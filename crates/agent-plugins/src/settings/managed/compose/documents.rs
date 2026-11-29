//! Part of the port of `src/settings/managed/compose.ts`: the helpers over the admin documents:
//! their rank, the behavior, the policy and the labels.

use super::ManagedBehavior;
use crate::js::{JsObject, JsValue, in_property_order};
use crate::settings::managed::admin_source::{AdminDocument, CONTROL_KEYS, source_traits};
use crate::settings::managed::combine::combine_sources;
use crate::settings::managed::cross_source::{CrossSourceInput, with_cross_source_keys};
use crate::settings::managed::login_keys::{
    login_keys_of, sign_in_requirement_of, with_sign_in_requirement, without_login_keys,
};

pub(super) fn rank_of(document: &AdminDocument) -> u8 {
    source_traits(document.source).rank
}
pub(super) fn is_admin(document: &AdminDocument) -> bool {
    source_traits(document.source).admin
}
pub(super) fn is_remote(document: &AdminDocument) -> bool {
    !source_traits(document.source).on_machine
}

pub(super) fn member(settings: &JsValue, key: &str) -> JsValue {
    settings.get(key).cloned().unwrap_or_default()
}

pub(crate) fn without(settings: &JsValue, drop: impl Fn(&str) -> bool) -> JsValue {
    let kept: JsObject = settings
        .as_object()
        .map(|members| {
            members
                .iter()
                .filter(|(name, _)| !drop(name))
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default();
    JsValue::Object(in_property_order(kept))
}

/// The documents, highest source first; two of one rank keep the order they came in.
pub(super) fn by_rank(documents: Vec<AdminDocument>) -> Vec<AdminDocument> {
    let mut ranked = documents;
    ranked.sort_by_key(|document| std::cmp::Reverse(rank_of(document)));
    ranked
}

/// `managedSourcesBehavior` is read "from the highest-priority source that carries either this key
/// or a policy key"; a lower source cannot opt itself in. Anything but `"merge"` is the default.
pub(super) fn behavior_of(admins: &[&AdminDocument]) -> ManagedBehavior {
    let carrier = admins.iter().find(|document| {
        document.delivers
            || document
                .raw
                .get("managedSourcesBehavior")
                .is_some_and(|value| !value.is_nullish())
    });
    let merge = carrier.and_then(|document| document.raw.get("managedSourcesBehavior"))
        == Some(&JsValue::from("merge"));
    if merge {
        ManagedBehavior::Merge
    } else {
        ManagedBehavior::FirstWins
    }
}

/// `modelOverrides` pairs with `availableModels`: a higher source that sets `availableModels` without it hides every source's.
pub(super) fn paired_model_overrides(used: &[JsValue], settings: JsValue) -> JsValue {
    let set = |key| {
        used.iter()
            .position(|source| !member(source, key).is_undefined())
    };
    match (set("modelOverrides"), set("availableModels")) {
        (Some(overrides), Some(available)) if available < overrides => {
            without(&settings, |name| name == "modelOverrides")
        }
        _ => settings,
    }
}

pub(super) fn without_control_keys(settings: &JsValue) -> JsValue {
    without(settings, |name| CONTROL_KEYS.contains(&name))
}

pub(super) fn policy_of(delivering: &[&AdminDocument], behavior: ManagedBehavior) -> JsValue {
    let merging = behavior == ManagedBehavior::Merge;
    let used = if merging {
        delivering
    } else {
        delivering.get(..1).unwrap_or_default()
    };
    let used_settings: Vec<JsValue> = used
        .iter()
        .map(|document| document.settings.clone())
        .collect();
    let settings = if merging {
        combine_sources(&used_settings)
    } else {
        used_settings
            .first()
            .cloned()
            .unwrap_or_else(|| JsValue::Object(JsObject::new()))
    };
    let crossed = with_cross_source_keys(
        &CrossSourceInput {
            admins: delivering
                .iter()
                .map(|document| document.settings.clone())
                .collect(),
            on_machine: delivering
                .iter()
                .map(|document| !is_remote(document))
                .collect(),
            merging,
        },
        settings,
    );
    let settings_of = |found: Option<&&AdminDocument>| {
        found
            .map(|document| document.settings.clone())
            .unwrap_or_default()
    };
    let machine = settings_of(delivering.iter().find(|document| !is_remote(document)));
    let remote = settings_of(delivering.iter().find(|document| is_remote(document)));
    let login = login_keys_of(&machine, &remote);
    let paired = paired_model_overrides(&used_settings, crossed);
    let JsValue::Object(mut joined) = without_login_keys(&paired) else {
        return JsValue::Object(JsObject::new());
    };
    joined.extend(login.as_object().cloned().unwrap_or_default());
    let policy = without_control_keys(&JsValue::Object(joined));
    with_sign_in_requirement(&policy, &sign_in_requirement_of(&machine))
}

pub(super) fn label_of(document: &AdminDocument) -> String {
    document
        .shape
        .clone()
        .unwrap_or_else(|| source_traits(document.source).status_label.to_owned())
}
