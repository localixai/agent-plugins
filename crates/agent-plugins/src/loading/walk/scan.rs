//! Part of the port of `src/loading/walk.ts`: the file helpers and the state of a scan.

use super::{DiscoverContext, ListedKind};
use crate::format::issues::PluginIssue;
use crate::format::listing::list_sorted;
use crate::format::locate::locate;
use crate::format::path_text::child_path;
use crate::js::JsValue;
use crate::loading::discover_config::Found;
use crate::loading::readers_text::DiscoveredFile;
use crate::ports::files::{DirectoryEntry, PluginFiles};

pub(super) const SKILL_FILE: &str = "SKILL.md";
/// A folder tree deeper than this is not scanned further: a port that reports no links cannot tell
/// the scan that a folder loops (judgment); a reported link is never entered by a nested scan.
pub(super) const MAX_DEPTH: usize = 16;

/// The file name without its last extension.
pub(super) fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.get(..dot).unwrap_or(name),
        _ => name,
    }
}

pub(super) fn base_name(path: &str) -> &str {
    path.rfind('/')
        .and_then(|slash| path.get(slash + 1..))
        .unwrap_or(path)
}

pub(super) fn file(path: String, name: String, directory: Option<String>) -> DiscoveredFile {
    DiscoveredFile {
        path: Some(path),
        name,
        directory,
        alone: None,
        entry: JsValue::Undefined,
    }
}

pub(super) const fn found(
    found: Vec<DiscoveredFile>,
    issues: Vec<PluginIssue>,
) -> Found<DiscoveredFile> {
    Found { found, issues }
}

/// A declared file is taken as given whatever its extension: the user named it.
pub(super) fn single(path: &str) -> Found<DiscoveredFile> {
    found(
        vec![file(
            path.to_owned(),
            stem(base_name(path)).to_owned(),
            None,
        )],
        Vec::new(),
    )
}

pub(super) async fn entries_of(context: &DiscoverContext, path: &str) -> Vec<DirectoryEntry> {
    let files: &dyn PluginFiles = &context.files;
    list_sorted(files, path, context.signal.as_ref())
        .await
        .unwrap_or_default()
}

/// Whether a scan enters a symlinked folder it finds (Claude Code 2.1.322, spec/judgments.md): a
/// skills scan follows a linked skill folder, a commands or agents scan does not enter a linked
/// folder at all; the flat kinds read no folders.
pub(super) const fn follows_links(kind: ListedKind) -> bool {
    matches!(kind, ListedKind::Skills)
}

/// One scan of one location, and the links it refused; for a nested scan, the extension and
/// whether a folder holding `SKILL.md` is one skill, and nothing under it is scanned (commands).
pub(super) struct Scan<'a> {
    pub(super) context: &'a DiscoverContext,
    pub(super) kind: ListedKind,
    pub(super) issues: Vec<PluginIssue>,
    pub(super) extension: Option<&'static str>,
    pub(super) skill_folders: bool,
}

pub(super) const fn start_scan(context: &DiscoverContext, kind: ListedKind) -> Scan<'_> {
    Scan {
        context,
        kind,
        issues: Vec::new(),
        extension: None,
        skill_folders: false,
    }
}

/// The folder `name` below `parent`, when the scan enters it: a link only where the kind follows
/// links, and then through `locate` like a declared path ("A symlink that leads outside the plugin"
/// is a path-escapes error, loading.md). Which of a folder and a link to it loads is
/// `discover-listed`'s (`keeperOf`).
pub(super) async fn enter(scan: &mut Scan<'_>, parent: &str, name: &str) -> Option<String> {
    let path = child_path(parent, name);
    let context = scan.context;
    let stat = context.files.stat(&path, context.signal.as_ref()).await;
    if !stat.is_some_and(|stat| stat.is_symlink) {
        return Some(path);
    }
    if !follows_links(scan.kind) {
        return None;
    }
    let located = locate(&context.located(), scan.kind.as_str(), &path, None).await;
    match located.issue {
        Some(issue) => {
            scan.issues.push(issue);
            None
        }
        None => Some(path),
    }
}

/// `one.isDirectory ? await enter(scan, parent, one.name) : undefined`.
pub(super) async fn child_of(
    scan: &mut Scan<'_>,
    parent: &str,
    one: &DirectoryEntry,
) -> Option<String> {
    if one.is_directory {
        enter(scan, parent, &one.name).await
    } else {
        None
    }
}

pub(super) fn done(scan: Scan<'_>, files: Vec<DiscoveredFile>) -> Found<DiscoveredFile> {
    found(files, scan.issues)
}

pub(super) fn has_extension(name: &str, extension: Option<&str>) -> bool {
    extension.is_none_or(|extension| name.ends_with(extension))
}
