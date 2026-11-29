//! Part of the port of `src/marketplace/install-errors.ts`: describing a marketplace source.

use crate::js::{JsValue, string_of};

/// A member of a source, `undefined` when it has none.
pub(super) fn member<'a>(source: &'a JsValue, key: &str) -> &'a JsValue {
    source.get(key).unwrap_or(&JsValue::Undefined)
}

/// Whether the source has the key (`key in source`).
pub(super) fn has(source: &JsValue, key: &str) -> bool {
    source
        .as_object()
        .is_some_and(|members| members.contains_key(key))
}

pub(super) fn ref_suffix(source: &JsValue) -> String {
    match member(source, "ref") {
        JsValue::Undefined => String::new(),
        other @ (JsValue::Null
        | JsValue::Bool(_)
        | JsValue::Number(_)
        | JsValue::String(_)
        | JsValue::Array(_)
        | JsValue::Object(_)) => format!("#{}", string_of(other)),
    }
}

/// One reading of a source per shape its fields give; the first that applies names it.
pub(super) fn describers(source: &JsValue) -> [Option<JsValue>; 8] {
    let text = |value: String| Some(JsValue::from(value));
    [
        has(source, "repo").then(|| {
            JsValue::from(format!(
                "github:{}{}",
                string_of(member(source, "repo")),
                ref_suffix(source)
            ))
        }),
        has(source, "package")
            .then(|| JsValue::from(format!("npm:{}", string_of(member(source, "package"))))),
        if has(source, "url") && has(source, "path") {
            text(format!(
                "git:{}{}",
                string_of(member(source, "url")),
                ref_suffix(source)
            ))
        } else {
            None
        },
        has(source, "hostPattern").then(|| member(source, "hostPattern").clone()),
        has(source, "pathPattern").then(|| member(source, "pathPattern").clone()),
        has(source, "path").then(|| member(source, "path").clone()),
        has(source, "plugins")
            .then(|| JsValue::from(format!("settings:{}", string_of(member(source, "name"))))),
        has(source, "url").then(|| member(source, "url").clone()),
    ]
}

/// A source as the "already added from a different source" message writes it: `github:acme/plugins`
/// for GitHub (the docs' example). Judgment (spec/judgments.md): the other kinds are written the
/// same way, `git:<url>`, `npm:<package>`, `settings:<name>`, and a URL or a path as it is.
#[must_use]
pub fn describe_source(source: &JsValue) -> String {
    let found = describers(source)
        .into_iter()
        .flatten()
        .find(|text| !matches!(text, JsValue::Undefined));
    match found {
        None => "skills-dir".to_owned(),
        Some(text) => string_of(&text),
    }
}

/// `Marketplace "<name>" is already added from a different source (<source>). To use this source
/// instead, remove that marketplace first with /plugin marketplace remove <name>.`
#[must_use]
pub fn already_added_from_different_source(name: &str, existing: &JsValue) -> String {
    format!(
        "Marketplace \"{name}\" is already added from a different source ({}). To use this source instead, remove that marketplace first with /plugin marketplace remove {name}.",
        describe_source(existing)
    )
}
