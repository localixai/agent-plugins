//! Ported from `src/loading/walk.ts` at sha256:969c0c2f977b, held to its vectors.
//!
//! How each directory-shaped component turns one existing location (a file or a folder, default or
//! declared) into the files it holds (plugins/manifest-reference.md, "Standard layout" and "Path-only
//! fields"; plugins/components.md for each kind). One strategy per kind, typed over the union.
//!
//! `WALKERS` is a table of functions in the TypeScript; here it is [`walk`], one async function
//! over the kind.

use serde::{Deserialize, Serialize};

use super::discover_config::Found;
use super::readers_text::DiscoveredFile;
use crate::format::layout::{ComponentKind, STANDARD_LAYOUT};
use crate::format::load_files::Files;
use crate::format::locate::LocateContext;
use crate::format::path_escape::LinkRoots;
use crate::format::path_text::{PathPlatform, child_path};
use crate::ports::files::{FileStat, PluginFiles};
use crate::ports::{BoxFuture, Signal};

mod scan;
use scan::{
    MAX_DEPTH, SKILL_FILE, Scan, base_name, child_of, done, entries_of, file, found, has_extension,
    single, start_scan, stem,
};

/// The kinds a manifest lists paths of, in the table's order.
pub const LISTED_KINDS: [ListedKind; 6] = [
    ListedKind::Skills,
    ListedKind::Commands,
    ListedKind::Agents,
    ListedKind::OutputStyles,
    ListedKind::Workflows,
    ListedKind::Themes,
];

/// One of `LISTED_KINDS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ListedKind {
    /// `skills`.
    Skills,
    /// `commands`.
    Commands,
    /// `agents`.
    Agents,
    /// `outputStyles`.
    OutputStyles,
    /// `workflows`.
    Workflows,
    /// `themes`.
    Themes,
}

impl ListedKind {
    /// The kind as the layout and the messages name it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Skills => "skills",
            Self::Commands => "commands",
            Self::Agents => "agents",
            Self::OutputStyles => "outputStyles",
            Self::Workflows => "workflows",
            Self::Themes => "themes",
        }
    }

    /// The component kind of the layout it is.
    #[must_use]
    pub const fn component(self) -> ComponentKind {
        match self {
            Self::Skills => ComponentKind::Skills,
            Self::Commands => ComponentKind::Commands,
            Self::Agents => ComponentKind::Agents,
            Self::OutputStyles => ComponentKind::OutputStyles,
            Self::Workflows => ComponentKind::Workflows,
            Self::Themes => ComponentKind::Themes,
        }
    }
}

/// What a walk reads of its context (`DiscoverContext`): the folder and what `locate` needs, and
/// the plugin's name.
#[derive(Clone, Debug)]
pub struct DiscoverContext {
    /// The plugin folder.
    pub files: Files,
    /// Whose path rules apply.
    pub platform: PathPlatform,
    /// Where the plugin and its marketplace really are.
    pub roots: Option<LinkRoots>,
    /// Cancels the reads.
    pub signal: Option<Signal>,
    /// The name components are namespaced under; also names a skill at the plugin root.
    pub plugin_name: String,
}

impl DiscoverContext {
    fn located(&self) -> LocateContext {
        LocateContext {
            files: self.files.clone(),
            platform: self.platform,
            roots: self.roots.clone(),
            signal: self.signal.clone(),
        }
    }
}

/// The direct children of a folder that are files of the kind's extension.
async fn scan_flat(
    context: &DiscoverContext,
    path: &str,
    extension: Option<&str>,
) -> Found<DiscoveredFile> {
    let entries = entries_of(context, path).await;
    let files = entries
        .iter()
        .filter(|one| one.is_file && has_extension(&one.name, extension))
        .map(|one| {
            file(
                child_path(path, &one.name),
                stem(&one.name).to_owned(),
                None,
            )
        })
        .collect();
    found(files, Vec::new())
}

async fn holds_skill(context: &DiscoverContext, folder: &str) -> bool {
    let path = child_path(folder, SKILL_FILE);
    context.files.exists(&path, context.signal.as_ref()).await
}

/// A skill folder found by a commands scan: named by its folder, never by its frontmatter `name`.
fn skill_folder(folder: &str, name: String) -> DiscoveredFile {
    file(
        child_path(folder, SKILL_FILE),
        name,
        Some(folder.to_owned()),
    )
}

/// What one child folder of a nested scan holds: a skill, or the files below it.
async fn nested_folder(
    scan: &mut Scan<'_>,
    folder: &str,
    name: &str,
    (prefix, depth): (&str, usize),
) -> Vec<DiscoveredFile> {
    if scan.skill_folders && holds_skill(scan.context, folder).await {
        return vec![skill_folder(folder, format!("{prefix}{name}"))];
    }
    scan_nested(scan, folder, &format!("{prefix}{name}:"), depth + 1).await
}

/// Files at any depth; every folder on the way becomes a `:`-joined segment of the name
/// (`agents/review/security.md` is `review:security`, `commands/db/migrate.md` is `db:migrate`).
/// Folder by folder in sorted order.
fn scan_nested<'a>(
    scan: &'a mut Scan<'_>,
    folder: &'a str,
    prefix: &'a str,
    depth: usize,
) -> BoxFuture<'a, Vec<DiscoveredFile>> {
    Box::pin(async move {
        if depth > MAX_DEPTH {
            return Vec::new();
        }
        let mut files = Vec::new();
        for one in entries_of(scan.context, folder).await {
            if let Some(child) = child_of(scan, folder, &one).await {
                files.extend(nested_folder(scan, &child, &one.name, (prefix, depth)).await);
            }
            if one.is_file && has_extension(&one.name, scan.extension) {
                let name = format!("{prefix}{}", stem(&one.name));
                files.push(file(child_path(folder, &one.name), name, None));
            }
        }
        files
    })
}

/// Skills: "each a directory of `<name>/SKILL.md` folders or one folder holding `SKILL.md`
/// directly" (manifest-reference, "Fields"). A folder with a `SKILL.md` of its own is one skill
/// named after it (the plugin root, named after the plugin: judgment, the frontmatter `name` decides
/// the rest); otherwise each child folder with a `SKILL.md` is a skill.
async fn skills(context: &DiscoverContext, path: &str, stat: &FileStat) -> Found<DiscoveredFile> {
    if !stat.is_directory {
        return found(Vec::new(), Vec::new());
    }
    let own = holds_skill(context, path).await;
    // J4.2 (oracle 2.1.330): a `SKILL.md` directly in the default `skills/` makes it the one skill too.
    if own {
        let name = if path == "." {
            &context.plugin_name
        } else {
            base_name(path)
        };
        let mut skill = file(
            child_path(path, SKILL_FILE),
            name.to_owned(),
            Some(path.to_owned()),
        );
        skill.alone = Some(true);
        return found(vec![skill], Vec::new());
    }
    let mut scan = start_scan(context, ListedKind::Skills);
    let mut files = Vec::new();
    for one in entries_of(context, path).await {
        if let Some(child) = child_of(&mut scan, path, &one).await
            && holds_skill(context, &child).await
        {
            files.push(file(child_path(&child, SKILL_FILE), one.name, Some(child)));
        }
    }
    done(scan, files)
}

async fn nested(
    kind: ListedKind,
    extension: Option<&'static str>,
    (context, path, stat): (&DiscoverContext, &str, &FileStat),
) -> Found<DiscoveredFile> {
    if !stat.is_directory {
        return single(path);
    }
    let mut scan = Scan {
        extension,
        ..start_scan(context, kind)
    };
    let files = scan_nested(&mut scan, path, "", 0).await;
    done(scan, files)
}

/// Output styles: the `.md` files of the folder and of its subfolders, each named by its own file
/// name, the subfolder no part of it (spec J6.4, oracle 2.1.325: `output-styles/sub/deep.md` is
/// `<plugin>:deep`). The frontmatter `name` decides the rest (format/output-style.ts).
async fn deep(
    kind: ListedKind,
    extension: Option<&'static str>,
    (context, path, stat): (&DiscoverContext, &str, &FileStat),
) -> Found<DiscoveredFile> {
    if !stat.is_directory {
        return single(path);
    }
    let mut scan = Scan {
        extension,
        ..start_scan(context, kind)
    };
    let files = scan_nested(&mut scan, path, "", 0).await;
    let files = files
        .into_iter()
        .map(|mut file| {
            if let Some(path) = &file.path {
                file.name = stem(base_name(path)).to_owned();
            }
            file
        })
        .collect();
    done(scan, files)
}

async fn flat(
    extension: Option<&'static str>,
    (context, path, stat): (&DiscoverContext, &str, &FileStat),
) -> Found<DiscoveredFile> {
    if stat.is_directory {
        scan_flat(context, path, extension).await
    } else {
        single(path)
    }
}

/// Commands and agents nest (components.md: `commands/db/migrate.md` is `/my-plugin:db:migrate`,
/// "agents ... loads recursively"); output styles read their subfolders without naming them
/// (`deep`); workflows and themes are one folder of files (judgment: the docs name `workflows/`
/// `.js` files and `themes/<slug>.json`, no nesting).
/// A declared agent file loads without subfolder names ("a file you list there loads without
/// subfolder names"): its name is its file name.
///
/// Commands, oracle 2.1.319 (spec/judgments.md): a folder holding `SKILL.md` that a commands scan
/// reaches is a skill named by its folder (`commands/nest/deep/SKILL.md` is `nest:deep`) and nothing
/// under it loads; a commands location that holds `SKILL.md` itself, the default `commands/`
/// included, is that one skill. Discovery hands these to the skills (`discoverComponents`).
async fn commands(context: &DiscoverContext, path: &str, stat: &FileStat) -> Found<DiscoveredFile> {
    if !stat.is_directory {
        return single(path);
    }
    if holds_skill(context, path).await {
        let name = if path == "." {
            &context.plugin_name
        } else {
            base_name(path)
        };
        return found(vec![skill_folder(path, name.to_owned())], Vec::new());
    }
    let mut scan = Scan {
        extension: STANDARD_LAYOUT.of(ComponentKind::Commands).extension,
        skill_folders: true,
        ..start_scan(context, ListedKind::Commands)
    };
    let files = scan_nested(&mut scan, path, "", 0).await;
    done(scan, files)
}

/// `WALKERS[kind](context, path, stat, declared)`: the files one location of the kind holds.
pub async fn walk(
    kind: ListedKind,
    context: &DiscoverContext,
    path: &str,
    stat: &FileStat,
    _declared: bool,
) -> Found<DiscoveredFile> {
    let at = (context, path, stat);
    match kind {
        ListedKind::Skills => skills(context, path, stat).await,
        ListedKind::Commands => commands(context, path, stat).await,
        ListedKind::Agents => {
            nested(
                kind,
                STANDARD_LAYOUT.of(ComponentKind::Agents).extension,
                at,
            )
            .await
        }
        ListedKind::OutputStyles => {
            deep(
                kind,
                STANDARD_LAYOUT.of(ComponentKind::OutputStyles).extension,
                at,
            )
            .await
        }
        ListedKind::Workflows => {
            flat(STANDARD_LAYOUT.of(ComponentKind::Workflows).extension, at).await
        }
        ListedKind::Themes => flat(STANDARD_LAYOUT.of(ComponentKind::Themes).extension, at).await,
    }
}
