//! Ported from `src/loading/ignored-folder.ts` at sha256:7408b8b51f47, held to its vectors.
//!
//! The warning for a default folder that exists and that a replacing manifest key leaves unscanned
//! (plugins/manifest-reference.md, "How each key combines with its default location"): "To avoid the
//! warning, set the key to a path inside that folder", and listing the folder itself keeps it. Only a
//! kind whose key replaces its default has a folder to ignore.

use crate::format::issues::{PluginIssue, warning};
use crate::format::layout::{ComponentKind, STANDARD_LAYOUT, declared_key};
use crate::format::load_files::Files;
use crate::format::messages::default_folder_ignored;
use crate::format::path_text::{PathPlatform, is_within, root_relative};
use crate::js::JsValue;
use crate::ports::Signal;
use crate::ports::files::PluginFiles;

/// What discovery asks of its context here: the manifest, the folder, the platform and the signal
/// (`DiscoverContext`).
#[derive(Debug)]
pub struct DiscoverContext {
    /// The manifest, when there is one.
    pub manifest: JsValue,
    /// The plugin folder.
    pub files: Files,
    /// Whose path rules apply.
    pub platform: PathPlatform,
    /// Cancels the reads.
    pub signal: Option<Signal>,
}

/// The warning for a default folder that exists and that a replacing manifest key leaves unscanned.
pub async fn ignored_folder_issues(
    kind: ComponentKind,
    declared_paths: &[String],
    context: &DiscoverContext,
) -> Vec<PluginIssue> {
    let Some(folder) = STANDARD_LAYOUT.of(kind).folder else {
        return Vec::new();
    };
    let Some(declared) = declared_key(&context.manifest, kind) else {
        return Vec::new();
    };
    let present = context.files.stat(folder, context.signal.as_ref()).await;
    if !present.is_some_and(|stat| stat.is_directory) {
        return Vec::new();
    }
    let keeps = declared_paths
        .iter()
        .any(|path| is_within(folder, &root_relative(path, context.platform)));
    if keeps {
        Vec::new()
    } else {
        vec![warning(
            declared.key,
            &default_folder_ignored(folder, declared.key),
        )]
    }
}
