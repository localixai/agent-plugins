//! Ported from `src/settings/general/command-lines.ts` at sha256:b7a596fb8af7, held to its vectors.
//!
//! settings-reference.md, "Status line and file suggestion gates": commands follow hook policy.

use std::sync::LazyLock;

use serde::Serialize;

use crate::format::issues::PluginIssue;
use crate::js::{JsObject, JsValue, property_order};
use crate::settings::hooks::custom_commands::CommandGates;
use crate::settings::layers::PolicyScope;
use crate::settings::repair::support::{RepairAt, Repaired, kept, must_be, note};
use crate::settings::view::PolicyView;
use crate::zod::{self, Schema};

/// The settings keys whose value is a command line.
pub const COMMAND_LINE_KEYS: [&str; 2] = ["statusLine", "fileSuggestion"];

/// The check of each optional field.
fn optional(key: &str) -> Option<fn(&JsValue) -> bool> {
    match key {
        "padding" => Some(|value| value.as_f64().is_some_and(f64::is_finite)),
        "refreshInterval" => Some(|value| {
            value
                .as_f64()
                .is_some_and(|number| number >= 1.0 && number.is_finite())
        }),
        "hideVimModeIndicator" => Some(JsValue::is_boolean),
        _ => None,
    }
}

/// Invalid optional fields are dropped individually; the required command must be readable.
static COMMAND: LazyLock<Schema> = LazyLock::new(|| zod::literal("command"));

/// The repair of a command line.
#[must_use]
pub fn command_line(value: &JsValue, at: &RepairAt) -> Repaired {
    let JsValue::Object(members) = value else {
        return must_be(at, "an object with type \"command\" and a command string");
    };
    let r#type = members.get("type").cloned().unwrap_or_default();
    if COMMAND.safe_parse(&r#type).is_err()
        || !members.get("command").is_some_and(JsValue::is_string)
    {
        return must_be(at, "an object with type \"command\" and a command string");
    }
    let mut issues: Vec<PluginIssue> = Vec::new();
    let mut kept_fields = JsObject::new();
    for (key, field) in property_order(members) {
        let valid = optional(key);
        if valid.is_none_or(|valid| valid(field)) {
            kept_fields.insert(key.clone(), field.clone());
            continue;
        }
        issues.push(note(
            at,
            &format!(".{key}"),
            &format!("\"{}.{key}\" is invalid; the field is dropped", at.key),
        ));
    }
    kept(JsValue::Object(kept_fields), issues)
}

/// Why a command line does not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Skipped {
    /// The policy turned it off.
    Off,
    /// Only managed settings may set it, and none does.
    Narrowed,
}

/// The command that runs and the scope that set it.
#[derive(Clone, Debug, Serialize)]
pub struct ScopedRun {
    /// The command line.
    pub value: JsValue,
    /// The scope that set it.
    pub scope: PolicyScope,
}

/// The selected command line, or why there is none.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandRead {
    /// What runs; `undefined` when nothing does.
    #[serde(serialize_with = "crate::js::value::serialize_or_undefined")]
    pub runs: Option<ScopedRun>,
    /// Why nothing runs, when the policy says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_because: Option<Skipped>,
}

/// The selected command, never an execution: the host supplies the hook policy's session gates.
pub fn read_command_line(
    view: &(impl PolicyView + ?Sized),
    key: &str,
    policy: &CommandGates,
) -> CommandRead {
    let off = match key {
        "statusLine" => policy.commands_disabled.status_line,
        "fileSuggestion" => policy.commands_disabled.file_suggestion,
        _ => false,
    };
    if off {
        return CommandRead {
            runs: None,
            skipped_because: Some(Skipped::Off),
        };
    }
    let narrowed = policy.command_settings_narrowed_to_managed;
    let holder = view
        .each_from_highest(key)
        .into_iter()
        .find(|entry| !narrowed || entry.scope == PolicyScope::Managed);
    let Some(holder) = holder else {
        return CommandRead {
            runs: None,
            skipped_because: narrowed.then_some(Skipped::Narrowed),
        };
    };
    CommandRead {
        runs: Some(ScopedRun {
            value: holder.value,
            scope: holder.scope,
        }),
        skipped_because: None,
    }
}

crate::registry::exports! {
    "settings/general/command-lines" {
        "COMMAND_LINE_KEYS" => ok || COMMAND_LINE_KEYS;
        "commandLine" => ok |value: JsValue, at: RepairAt| command_line(&value, &at);
    }
}
