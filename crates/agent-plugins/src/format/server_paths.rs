//! Ported from `src/format/server-paths.ts` at sha256:10566f3d632c, held to its vectors.
//!
//! An `mcpServers` or `lspServers` file path that is absolute or has a `..` part is not read, even
//! when it stays inside the plugin; the rest of the plugin loads, without the servers that file
//! defines (spec §2.5 item 2, §17.18.12). The validator still reports such a path as the error §2.5
//! gives; loading drops it with this message instead.

use crate::format::issues::{PluginIssue, warning};
use crate::js::{JsObject, JsValue};

const SERVER_KEYS: [&str; 2] = ["mcpServers", "lspServers"];

fn component(key: &str) -> &'static str {
    if key == "mcpServers" {
        "mcp-servers"
    } else {
        "lsp-servers"
    }
}

/// `/^(?:[/\\]|[A-Za-z]:)/`.
fn is_absolute(path: &str) -> bool {
    let mut chars = path.chars();
    match chars.next() {
        Some('/' | '\\') => true,
        Some(letter) if letter.is_ascii_alphabetic() => chars.next() == Some(':'),
        _ => false,
    }
}

fn has_parent_part(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| part == "..")
}

/// A server file path loading does not read.
fn not_read(value: &JsValue) -> Option<&str> {
    value
        .as_str()
        .filter(|path| is_absolute(path) || has_parent_part(path))
}

/// `mcp-servers path not read: ./sub/../x.json is absolute or has a ".." part`.
fn not_read_issue(key: &str, path: &str) -> PluginIssue {
    warning(
        key,
        &format!(
            "{} path not read: {path} is absolute or has a \"..\" part",
            component(key)
        ),
    )
}

fn drop_one(key: &str, value: &JsValue) -> (Option<JsValue>, Vec<PluginIssue>) {
    if let Some(path) = not_read(value) {
        return (None, vec![not_read_issue(key, path)]);
    }
    let Some(entries) = value.as_array() else {
        return (Some(value.clone()), Vec::new());
    };
    let issues = entries
        .iter()
        .filter_map(not_read)
        .map(|path| not_read_issue(key, path))
        .collect();
    let kept = entries
        .iter()
        .filter(|entry| not_read(entry).is_none())
        .cloned()
        .collect::<Vec<_>>();
    (Some(JsValue::from(kept)), issues)
}

/// The manifest without the server paths loading does not read, and a message for each.
#[must_use]
pub fn without_unread_server_paths(manifest: &JsObject) -> (JsObject, Vec<PluginIssue>) {
    let mut kept = manifest.clone();
    let mut issues = Vec::new();
    for key in SERVER_KEYS {
        let Some(value) = manifest.get(key) else {
            continue;
        };
        let (one, found) = drop_one(key, value);
        issues.extend(found);
        match one {
            None => {
                kept.shift_remove(key);
            }
            Some(one) => {
                kept.insert(key.to_owned(), one);
            }
        }
    }
    (kept, issues)
}

crate::registry::exports! {
    "format/server-paths" {
        "withoutUnreadServerPaths" => ok |manifest: JsObject| {
            #[derive(serde::Serialize)]
            struct Kept {
                manifest: JsObject,
                issues: Vec<PluginIssue>,
            }
            let (manifest, issues) = without_unread_server_paths(&manifest);
            Kept { manifest, issues }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_and_climbing_paths_are_not_read() {
        assert!(is_absolute("/x") && is_absolute("C:x") && is_absolute("\\x"));
        assert!(!is_absolute("./x"));
        assert!(has_parent_part("./sub/../x.json"));
        assert!(!has_parent_part("./a..b"));
    }
}
