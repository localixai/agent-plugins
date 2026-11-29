//! Part of the port of `src/format/hooks-settings.ts`: reading a hooks file.

use super::{
    FILE_KEYS, HooksRead, HooksReadOptions, HooksSettings, is_event, is_guarded,
    read_hooks_settings,
};
use crate::format::issues::error;
use crate::js::{JsObject, JsValue};
use crate::protocol::is_record::is_record;

/// A matcher group with handlers: an object whose `hooks` is a non-empty list.
pub(super) fn holds_handlers(group: &JsValue) -> bool {
    is_record(group)
        && group
            .get("hooks")
            .and_then(JsValue::as_array)
            .is_some_and(|hooks| !hooks.is_empty())
}

/// Whether a hooks file holds, outside its `hooks` object, what may be a guard (oracle 2.1.319): a
/// `PreToolUse` or `PermissionRequest` key that is anything but null or an empty list, or a key that
/// is no hook event holding a matcher group with handlers (`_comment: ["text"]` is harmless). Another known event there is ignored.
pub(super) fn stray_guard(raw: &JsObject) -> bool {
    raw.iter().any(|(key, value)| {
        if FILE_KEYS.contains(&key.as_str()) {
            return false;
        }
        if is_guarded(key) {
            return !matches!(value, JsValue::Null) && !value.as_array().is_some_and(Vec::is_empty);
        }
        !is_event(key)
            && value
                .as_array()
                .is_some_and(|groups| groups.iter().any(holds_handlers))
    })
}

/// Reads `hooks/hooks.json`: `{ "hooks": { <event>: [ { matcher?, hooks: [ <handler> ] } ] } }`.
/// Other top-level keys are ignored: `modules` belongs to the mods reader (components.md, "Hooks"),
/// and a file with `modules` alone holds no hooks.
#[must_use]
pub fn read_hooks_file(raw: &JsValue, options: HooksReadOptions) -> HooksRead {
    let Some(members) = raw.as_object().filter(|_| is_record(raw)) else {
        return HooksRead {
            hooks: HooksSettings::new(),
            issues: vec![error("hooks", "The hooks file must be a JSON object")],
            ..HooksRead::default()
        };
    };
    let rejects = options.lenient() && stray_guard(members);
    if let Some(wrapped) = members.get("hooks") {
        return read_wrapped(wrapped, rejects, options);
    }
    // A mod-only file (`modules` with no `hooks`) is valid (mods/reference.md, "Files"): no hooks.
    if members.contains_key("modules") && !rejects {
        return HooksRead::default();
    }
    HooksRead {
        hooks: HooksSettings::new(),
        rejects_plugin: rejects.then_some(true),
        issues: vec![error(
            "hooks",
            "The hooks file has no top-level \"hooks\" key: a file with only the event map, without that wrapper, fails to load",
        )],
        rejects_first: true,
    }
}

/// The `hooks` object of a hooks file; `rejects`: the file also holds a stray list outside it.
pub(super) fn read_wrapped(
    wrapped: &JsValue,
    rejects: bool,
    options: HooksReadOptions,
) -> HooksRead {
    let lenient = options.lenient();
    let empty = JsValue::Object(JsObject::new());
    let given = if matches!(wrapped, JsValue::Null) && lenient {
        &empty
    } else {
        wrapped
    };
    let read = read_hooks_settings(given, options);
    let wrong_shape = lenient && !matches!(wrapped, JsValue::Null) && !is_record(wrapped);
    if !(rejects || wrong_shape || read.rejects_plugin == Some(true)) {
        return read;
    }
    let mut issues = Vec::new();
    if rejects {
        issues.push(error(
            "hooks",
            "An event list is declared at the top level, outside the \"hooks\" object",
        ));
    }
    issues.extend(read.issues);
    HooksRead {
        hooks: read.hooks,
        issues,
        rejects_plugin: Some(true),
        rejects_first: false,
    }
}
