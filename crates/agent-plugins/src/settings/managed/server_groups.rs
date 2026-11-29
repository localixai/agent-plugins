//! Ported from `src/settings/managed/server-groups.ts` at sha256:84eb63adb31d, held to its vectors.
//!
//! Group configurations of server-managed settings (spec §14.3.7; an Enterprise plan). Which
//! configuration a member receives is decided where the settings are delivered; this is that
//! decision over plain data, for a host or gateway that delivers them. To the client the delivered
//! configuration is the whole server-managed source (§14.2).

use serde::Deserialize;

use crate::js::{JsObject, JsValue, property_order};

/// A group's configuration.
#[derive(Clone, Debug, Deserialize)]
pub struct GroupConfiguration {
    /// A group the identity provider syncs through SCIM, or a custom group of the admin console.
    pub group: String,
    /// Its settings.
    pub settings: JsValue,
}

/// What the organization configured.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupedDelivery {
    /// The organization switched to group-based mode (never with HIPAA enabled).
    pub group_based: bool,
    /// The organization-wide configuration.
    #[serde(default)]
    pub organization: JsValue,
    /// The groups' configurations, highest rank first.
    pub groups: Vec<GroupConfiguration>,
    /// The configuration of everyone no ranked group covers.
    #[serde(default)]
    pub catch_all: JsValue,
}

/// The member the configuration is for.
#[derive(Clone, Debug, Deserialize)]
pub struct DeliveryMember {
    /// Their groups.
    pub groups: Vec<String>,
}

/// The session the configuration is for: a local session, or a cloud or remote Cowork one.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct DeliverySession {
    /// A local session.
    pub local: bool,
}

/// `a ?? b`.
fn nullish_or(first: &JsValue, second: &JsValue) -> JsValue {
    if first.is_nullish() { second } else { first }.clone()
}

fn for_member(delivery: &GroupedDelivery, groups: &[String]) -> JsValue {
    if !delivery.group_based {
        return delivery.organization.clone();
    }
    let ranked = delivery
        .groups
        .iter()
        .find(|configuration| groups.contains(&configuration.group));
    nullish_or(
        ranked.map_or(&JsValue::Undefined, |found| &found.settings),
        &delivery.catch_all,
    )
}

/// "A group's `availableModels` holds only in local sessions; cloud and remote Cowork sessions take
/// `availableModels` from the catch-all, or from the organization-wide configuration when no
/// catch-all is set, even in group-based mode."
fn with_cloud_models(settings: &JsValue, delivery: &GroupedDelivery) -> JsValue {
    let source = nullish_or(&delivery.catch_all, &delivery.organization);
    let mut rest: JsObject = settings
        .as_object()
        .map(|members| {
            property_order(members)
                .into_iter()
                .filter(|(name, _)| name.as_str() != "availableModels")
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default();
    match source.get("availableModels") {
        Some(models) if !models.is_undefined() => {
            rest.insert("availableModels".to_owned(), models.clone());
        }
        _ => {}
    }
    JsValue::Object(rest)
}

/// The configuration a member receives: the highest-ranked one among their groups, else the
/// catch-all, else none (only endpoint-managed settings apply); never a merge of two.
#[must_use]
pub fn delivered_configuration(
    delivery: &GroupedDelivery,
    member: &DeliveryMember,
    session: DeliverySession,
) -> JsValue {
    let settings = for_member(delivery, &member.groups);
    if settings.is_undefined() || session.local || !delivery.group_based {
        return settings;
    }
    with_cloud_models(&settings, delivery)
}

crate::registry::exports! {
    "settings/managed/server-groups" {
        "deliveredConfiguration" => ok
            |delivery: GroupedDelivery, member: DeliveryMember, session: DeliverySession|
            delivered_configuration(&delivery, &member, session);
    }
}
