//! Part of the port of `src/loading/discover-listed.ts`: where a kind's files are declared or found
//! by default, and the command map.

use super::DiscoverContext;
use crate::format::layout::{STANDARD_LAYOUT, declared_key};
use crate::format::locate::{locate, missing_at};
use crate::format::path_text::root_relative;
use crate::js::{JsObject, JsValue, promise_all};
use crate::loading::discover_config::Found;
use crate::loading::readers_text::DiscoveredFile;
use crate::loading::walk::ListedKind;
use crate::ports::BoxFuture;
use crate::ports::files::PluginFiles as _;

/// The `commands` object map of a manifest, when it uses one.
pub(super) fn command_map_of(manifest: &JsValue) -> Option<&JsObject> {
    match manifest.get("commands") {
        Some(JsValue::Object(commands)) => Some(commands),
        _ => None,
    }
}

/// The `source` of every entry of a `commands` object map.
pub(super) fn map_sources(map: &JsObject) -> Vec<String> {
    map.values()
        .filter_map(|entry| {
            entry
                .get("source")
                .and_then(JsValue::as_str)
                .map(str::to_owned)
        })
        .collect()
}

/// Every path a manifest value names: a path, an array of paths, or the sources of a command map.
pub(super) fn declared_paths(value: &JsValue) -> Vec<String> {
    match value {
        JsValue::String(path) => vec![path.clone()],
        JsValue::Array(entries) => entries
            .iter()
            .filter_map(|entry| entry.as_str().map(str::to_owned))
            .collect(),
        JsValue::Undefined
        | JsValue::Null
        | JsValue::Bool(_)
        | JsValue::Number(_)
        | JsValue::Object(_) => Vec::new(),
    }
}

/// The locations scanned when the manifest does not set the key. Skills have one more: "a `SKILL.md`
/// at the plugin root, with no `skills/` directory and no `skills` manifest key loads as one skill"
/// (components.md, "Skills").
pub(super) async fn default_locations(
    kind: ListedKind,
    context: &DiscoverContext,
) -> Found<String> {
    let standard = Found {
        found: vec![STANDARD_LAYOUT.of(kind.component()).location.to_owned()],
        issues: Vec::new(),
    };
    if kind == ListedKind::Skills && !context.scan_default_skills {
        return Found {
            found: Vec::new(),
            issues: Vec::new(),
        };
    }
    if kind != ListedKind::Skills || declared_key(&context.manifest, kind.component()).is_some() {
        return standard;
    }
    let skills = STANDARD_LAYOUT.of(kind.component()).location;
    let folder = context.files.stat(skills, context.signal.as_ref()).await;
    if folder.is_some_and(|stat| stat.is_directory) {
        return standard;
    }
    let root = locate(&context.located(), kind.as_str(), "SKILL.md", Some(true)).await;
    if let Some(issue) = root.issue {
        return Found {
            found: standard.found,
            issues: vec![issue],
        };
    }
    if root.stat.is_some_and(|stat| stat.is_file) {
        Found {
            found: vec![".".to_owned()],
            issues: Vec::new(),
        }
    } else {
        standard
    }
}

/// The entries of a `commands` object map: a file named by `source`, or inline `content`.
pub(super) async fn command_map(
    map: &JsObject,
    context: &DiscoverContext,
) -> Found<DiscoveredFile> {
    let located = context.located();
    let reads: Vec<BoxFuture<'_, Found<DiscoveredFile>>> = map
        .iter()
        .map(|(name, entry)| -> BoxFuture<'_, Found<DiscoveredFile>> {
            let located = &located;
            Box::pin(async move {
                let file = |path| DiscoveredFile {
                    path,
                    name: name.clone(),
                    directory: None,
                    alone: None,
                    entry: entry.clone(),
                };
                let Some(source) = entry.get("source").and_then(JsValue::as_str) else {
                    return Found {
                        found: vec![file(None)],
                        issues: Vec::new(),
                    };
                };
                let at = locate(located, "commands", source, None).await;
                if let Some(issue) = at.issue {
                    return Found {
                        found: Vec::new(),
                        issues: vec![issue],
                    };
                }
                if at.stat.is_none() {
                    let issues = vec![missing_at(located, "commands", source)];
                    return Found {
                        found: Vec::new(),
                        issues,
                    };
                }
                let path = root_relative(source, context.platform);
                Found {
                    found: vec![file(Some(path))],
                    issues: Vec::new(),
                }
            })
        })
        .collect();
    flatten(promise_all(reads).await)
}

/// Every step's files, then every step's issues.
pub(super) fn flatten(steps: Vec<Found<DiscoveredFile>>) -> Found<DiscoveredFile> {
    let mut found = Vec::new();
    let mut issues = Vec::new();
    for step in steps {
        found.extend(step.found);
        issues.extend(step.issues);
    }
    Found { found, issues }
}
