//! Part of the port of `src/loading/validate/marketplace-target.ts`: the hooks files of an entry
//! the marketplace lists by relative path (`entryHooksIssues`).

use indexmap::IndexSet;

use super::EntryManifest;
use crate::format::validate::finding::ValidationIssue;
use crate::js::{JsValue, promise_all};
use crate::loading::validate::components::manifest_paths;
use crate::loading::validate::json_files::hooks_file_issues;
use crate::loading::validate::paths::child_of;
use crate::ports::files::PluginFiles;
use crate::ports::{BoxFuture, Signal};

/// The hooks files of a plugin the marketplace lists by relative path: `hooks/hooks.json` and the
/// files its manifest's `hooks` names, reported as a plugin run reports them (spec §17.13.3, J17.35).
pub(super) async fn entry_hooks_issues(
    files: &dyn PluginFiles,
    dir: Option<&str>,
    manifest: &EntryManifest,
    signal: Option<&Signal>,
) -> Vec<ValidationIssue> {
    let Some(dir) = dir else {
        return Vec::new();
    };
    if matches!(
        manifest,
        EntryManifest::Linked { .. } | EntryManifest::NotADirectory { .. }
    ) {
        return Vec::new();
    }
    let declared = if let EntryManifest::Manifest { value, .. } = manifest
        && value.is_object()
    {
        manifest_paths(value.get("hooks").unwrap_or(&JsValue::Undefined))
    } else {
        Vec::new()
    };
    let paths: IndexSet<String> = std::iter::once("hooks/hooks.json".to_owned())
        .chain(declared)
        .collect();
    let reads: Vec<BoxFuture<'_, Vec<ValidationIssue>>> = paths
        .iter()
        .map(|path| -> BoxFuture<'_, Vec<ValidationIssue>> {
            let path = child_of(dir, path);
            Box::pin(async move { hooks_file_issues(files, &path, signal).await })
        })
        .collect();
    promise_all(reads).await.into_iter().flatten().collect()
}
