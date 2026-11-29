//! Ported from `src/loading/load-plugin.ts` at sha256:81d22085bf55, held to its vectors.
//!
//! Loading a plugin folder into a typed `Plugin`: the host's files a port the core asks through one
//! load's view of it (`format/load_files.rs`).

use serde::Serialize;

use super::component_readers::ReaderContext;
use super::discover::{DiscoverOptions, discover_components};
use super::load_notes::{EngineInput, engine_gate};
use super::manifest_gate::{GateOptions, manifest_gate};
use super::plugin_model::LoadedPlugin;
use crate::format::issues::{PluginIssue, error};
use crate::format::layout::{ComponentKind, STANDARD_LAYOUT};
use crate::format::load_files::{Files, load_files};
use crate::format::locate::LocateOptions;
use crate::format::manifest::read_manifest;
use crate::format::marketplace::entry_merge::merge_entry_with_manifest;
use crate::format::marketplace::types::MarketplaceEntry;
use crate::format::mcp_bundles::BundleOpener;
use crate::format::mcp_sources::CollectOptions;
use crate::format::names::name_load_issues;
use crate::format::path_escape::LinkRoots;
use crate::format::path_text::PathPlatform;
use crate::format::plugin_notes::PluginNote;
use crate::format::read_json::{JsonRead, read_json};
use crate::js::JsValue;
use crate::ports::PortFailure;
use crate::ports::Signal;
use crate::ports::files::PluginFiles;
use read::{Noted, read_plugin};

mod read;

/// What a load is given (`LoadPluginInput`).
#[derive(Clone, Debug)]
pub struct LoadPluginInput {
    /// Read access to the plugin folder: its root is the plugin root.
    pub files: Files,
    /// The name to load a plugin without a manifest under: "the plugin name then comes from the
    /// marketplace entry, or from the directory name when you load the plugin with `--plugin-dir`"
    /// (manifest-reference.md, "Manifest file"). The manifest's `name` wins when there is one.
    pub fallback_name: Option<String>,
    /// Opens `.mcpb` and `.dxt` bundles named by `mcpServers`; without it a bundle is a warning.
    pub bundles: Option<BundleOpener>,
    /// The platform the host runs on; a backslash in a declared path escapes the plugin on `posix`.
    pub platform: Option<PathPlatform>,
    /// Where the plugin and its marketplace really are, so a link to another plugin of the
    /// marketplace loads.
    pub roots: Option<LinkRoots>,
    /// The marketplace entry the plugin is installed from (`readMarketplace`), its `strict`
    /// included: the plugin loads with the manifest `mergeEntryWithManifest` gives
    /// (plugins/manifest-reference.md, "How entry fields combine with `plugin.json`"). Its name
    /// loads a plugin without `plugin.json`, ahead of `fallbackName`.
    pub entry: Option<MarketplaceEntry>,
    /// The running client's version, such as `2.1.330`: a plugin whose `engines["claude-code"]`
    /// range excludes it does not load (spec §2.4). Absent, the range is not checked.
    pub client_version: Option<String>,
    /// The plugin is read from a local folder (`--plugin-dir`, or in place from a marketplace
    /// added from a local path): outside its `engines` range it loads anyway, with a note (§2.4).
    pub local_folder: Option<bool>,
    /// Aborts the load.
    pub signal: Option<Signal>,
}

/// The manifest step (`ManifestStep`).
#[derive(Clone, Debug, Serialize)]
pub struct ManifestStep {
    /// Whether `.claude-plugin/plugin.json` exists.
    pub present: bool,
    /// The manifest that loaded; `undefined` without one.
    pub manifest: JsValue,
    /// What was wrong.
    pub issues: Vec<PluginIssue>,
    /// What the plugin loads with that `claude plugin list` notes.
    pub notes: Vec<PluginNote>,
}

/// Reads the optional manifest: absent is fine, unreadable JSON or a manifest with an error is not.
///
/// # Errors
///
/// A file the host refused to read.
pub async fn load_manifest(
    files: &dyn PluginFiles,
    signal: Option<&Signal>,
) -> Result<ManifestStep, PortFailure> {
    let location = STANDARD_LAYOUT.of(ComponentKind::Manifest).location;
    if !files.exists(location, signal).await {
        return Ok(ManifestStep {
            present: false,
            manifest: JsValue::Undefined,
            issues: Vec::new(),
            notes: Vec::new(),
        });
    }
    let raw = match read_json(files, location, signal).await? {
        JsonRead::Problem { problem, .. } => {
            let message = format!("{location} could not be read as JSON: {problem}");
            return Ok(ManifestStep {
                present: true,
                manifest: JsValue::Undefined,
                issues: vec![error(location, &message)],
                notes: Vec::new(),
            });
        }
        JsonRead::Value { value } => value,
    };
    let read = read_manifest(&raw);
    Ok(ManifestStep {
        present: true,
        manifest: read.manifest,
        issues: read.issues,
        notes: read.notes,
    })
}

/// The manifest the plugin loads with: its own, or, from a marketplace entry, the merge of the two.
struct MergedStep {
    manifest: JsValue,
    issues: Vec<PluginIssue>,
    notes: Vec<PluginNote>,
    scan_default_skills: bool,
    replaced_hook_events: Vec<String>,
}

/// The manifest step of a load, or why the plugin does not load: a `plugin.json` that fails, or an
/// entry whose merge with it fails (the strict conflict); the outer `Err` is a file the host
/// refused to read.
async fn manifest_for(
    files: &Files,
    entry: Option<&MarketplaceEntry>,
    signal: Option<&Signal>,
) -> Result<Result<MergedStep, Vec<PluginIssue>>, PortFailure> {
    let own = load_manifest(files, signal).await?;
    if own.present && own.manifest.is_undefined() {
        return Ok(Err(own.issues));
    }
    let step = with_entry(own, entry);
    if step.manifest.is_undefined() && entry.is_some() {
        return Ok(Err(step.issues));
    }
    Ok(Ok(step))
}

fn with_entry(read: ManifestStep, entry: Option<&MarketplaceEntry>) -> MergedStep {
    let Some(entry) = entry else {
        return MergedStep {
            manifest: read.manifest,
            issues: read.issues,
            notes: read.notes,
            scan_default_skills: true,
            replaced_hook_events: Vec::new(),
        };
    };
    let merge = merge_entry_with_manifest(entry, read.manifest.as_object());
    let mut issues = read.issues;
    issues.extend(merge.issues);
    MergedStep {
        manifest: merge.manifest.map_or(JsValue::Undefined, JsValue::Object),
        issues,
        notes: read.notes,
        scan_default_skills: merge.scan_default_skills,
        replaced_hook_events: merge.replaced_hook_events,
    }
}

const NO_NAME: &str = "The plugin has no manifest and no name to load it under: pass the marketplace entry name or the directory name";

/// The manifest's name, else the fallback; a manifest-less plugin with neither does not load
/// (judgment).
fn name_of(manifest: &JsValue, fallback_name: Option<&str>) -> (Option<String>, Vec<PluginIssue>) {
    if !manifest.is_undefined() {
        let name = manifest
            .get("name")
            .and_then(JsValue::as_str)
            .unwrap_or_default();
        return (Some(name.to_owned()), Vec::new());
    }
    let Some(fallback_name) = fallback_name else {
        return (None, vec![error("name", NO_NAME)]);
    };
    let issues = name_load_issues(fallback_name);
    let name = issues.is_empty().then(|| fallback_name.to_owned());
    (name, issues)
}

/// What the engines check reads from the input.
fn engine_input(input: &LoadPluginInput) -> EngineInput<'_> {
    EngineInput {
        client_version: input.client_version.as_deref(),
        local_folder: input.local_folder,
    }
}

/// The name the plugin loads under, or why it does not load: no name, or an `engines` range that
/// excludes the client (spec §2.4).
fn admitted(step: &MergedStep, input: &LoadPluginInput) -> (Option<String>, Vec<PluginIssue>) {
    let (name, mut issues) = name_of(&step.manifest, input.fallback_name.as_deref());
    let Some(name) = name else {
        return (None, issues);
    };
    match engine_gate(&step.manifest, &name, engine_input(input)) {
        Some(refused) => {
            issues.push(refused);
            (None, issues)
        }
        None => (Some(name), issues),
    }
}

/// A load that gives no plugin.
const fn not_loaded(issues: Vec<PluginIssue>) -> LoadedPlugin {
    LoadedPlugin {
        plugin: None,
        issues,
        debug: None,
        notes: None,
    }
}

/// What decides whether a declared path leaves the plugin, from the input.
fn discover_options_of(input: &LoadPluginInput) -> LocateOptions {
    LocateOptions {
        platform: input.platform,
        roots: input.roots.clone(),
        signal: input.signal.clone(),
    }
}

/// MCP paths are contained by the same rule as every other component path.
fn mcp_options(input: &LoadPluginInput) -> CollectOptions {
    CollectOptions {
        platform: input.platform,
        roots: input.roots.clone(),
        signal: input.signal.clone(),
        bundles: input.bundles.clone(),
    }
}

/// Loads a plugin folder into a typed `Plugin` (docs/API.md, "Loading"): the optional manifest,
/// every component in the standard layout and the manifest's paths, each reader's issues
/// collected. The plugin is `undefined` only when it does not load at all: a plugin
/// folder or manifest that cannot be checked or leads outside (`manifestGate`), a manifest that is
/// not valid JSON or fails validation, no name to load it under, a guard hook that cannot be read
/// or an inline MCP server of the manifest that cannot be read (oracle 2.1.319,
/// spec/judgments.md). Any other problem (a path that is missing or escapes the plugin, a file
/// Claude Code would skip) is an issue and skips that component, as the docs say for paths ("the
/// plugin loads without that component"); the rest loads (spec/judgments.md).
///
/// # Errors
///
/// A file the host refused to read.
pub async fn load_plugin(input: LoadPluginInput) -> Result<LoadedPlugin, PortFailure> {
    let signal = input.signal.clone();
    let files = load_files(input.files.clone(), signal.clone());
    let located = discover_options_of(&input);
    let gate_options = GateOptions {
        roots: located.roots.clone(),
        platform: located.platform,
        signal: located.signal.clone(),
    };
    if let Some(gate) = manifest_gate(&files, &gate_options).await {
        return Ok(not_loaded(vec![gate]));
    }
    let step = match manifest_for(&files, input.entry.as_ref(), signal.as_ref()).await? {
        Ok(step) => step,
        Err(failed) => return Ok(not_loaded(failed)),
    };
    let (name, named_issues) = admitted(&step, &input);
    let mut issues = step.issues;
    issues.extend(named_issues);
    let Some(name) = name else {
        return Ok(not_loaded(issues));
    };
    let options = DiscoverOptions {
        locate: located,
        scan_default_skills: Some(step.scan_default_skills),
    };
    let discovered =
        discover_components(files.clone(), step.manifest.clone(), &name, options).await;
    let context = ReaderContext {
        files,
        manifest: step.manifest,
        plugin_name: name,
        discovered,
        mcp: mcp_options(&input),
        replaced_hook_events: step.replaced_hook_events,
        signal,
    };
    let noted = Noted {
        step: step.notes,
        engines: engine_input(&input),
    };
    read_plugin(context, issues, noted).await
}
