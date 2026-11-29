//! Ported from `src/loading/validate/marketplace-target.ts` at sha256:dee13d057204, held to its vectors.
//!
//! Validating a marketplace folder: `.claude-plugin/marketplace.json`, then the `plugin.json` of
//! each entry whose source is a folder inside the marketplace.

use crate::format::marketplace::entries::EntrySlot;
use crate::format::marketplace::marketplace::{EntryReader, validate_marketplace};
use crate::format::marketplace::marketplace_name_lists::OFFICIAL_NAMES;
use crate::format::marketplace::plugin_source::parse_plugin_source;
use crate::format::marketplace::types::{MarketplaceContext, PluginSource};
use crate::format::names::NameContext;
use crate::format::read_json::{JsonRead, invalid_json_syntax, read_json};
use crate::format::validate::finding::{ValidationIssue, error_in, in_file, warning_in};
use crate::format::validate::plugin_manifest::{ManifestOptions, check_plugin_manifest};
use crate::js::Map;
use crate::js::{JsValue, promise_all};
use crate::loading::validate::links::is_link;
use crate::loading::validate::paths::{child_of, plugin_path};
use crate::loading::validate::plugin_target::{ClaimSite, claim_issues};
use crate::ports::PortFailure;
use crate::ports::files::PluginFiles;
use crate::ports::{BoxFuture, Signal};

mod entries;
mod hooks;
pub use entries::MarketplaceFolder;
use entries::{broken_entry, dotted, text_of};
use hooks::entry_hooks_issues;

const MARKETPLACE_FILE: &str = ".claude-plugin/marketplace.json";
const ENTRY_MANIFEST: &str = ".claude-plugin/plugin.json";

/// What an entry's own `plugin.json` turned out to be.
enum EntryManifest {
    Manifest { dir: String, value: JsValue },
    Unparsed { dir: String, problem: String },
    NotADirectory { dir: String },
    Linked { via: LinkedVia },
    None,
}

/// What of an entry's folder is a link.
#[derive(Clone, Copy)]
enum LinkedVia {
    Path,
    File,
}

/// The folder of a source inside the marketplace; the other kinds are read from elsewhere.
fn local_path(source: &PluginSource) -> Option<String> {
    if let PluginSource::Relative { path, .. } = source {
        Some(plugin_path(path))
    } else {
        None
    }
}

/// The local folder an entry's `source` names, as a `PluginFiles` path.
fn local_dir(entry: &JsValue, index: usize, plugin_root: Option<&str>) -> Option<String> {
    let JsValue::Object(entry) = entry else {
        return None;
    };
    let slot = EntrySlot {
        index: u32::try_from(index).unwrap_or(u32::MAX),
        plugin_root: plugin_root.map(str::to_owned),
        context: MarketplaceContext::default(),
        mode: None,
    };
    let source = entry.get("source").unwrap_or(&JsValue::Undefined);
    let read = parse_plugin_source(source, &slot);
    read.source.as_ref().and_then(local_path)
}

async fn read_entry_manifest(
    files: &dyn PluginFiles,
    dir: Option<String>,
    signal: Option<&Signal>,
) -> Result<EntryManifest, PortFailure> {
    let Some(dir) = dir else {
        return Ok(EntryManifest::None);
    };
    let stat = files.stat(&dir, signal).await;
    if stat.is_some_and(|stat| stat.is_file) {
        return Ok(EntryManifest::NotADirectory { dir });
    }
    let path = child_of(&dir, ENTRY_MANIFEST);
    for folder in [dir.clone(), child_of(&dir, ".claude-plugin")] {
        if is_link(files, &folder, signal).await {
            return Ok(EntryManifest::Linked {
                via: LinkedVia::Path,
            });
        }
    }
    if is_link(files, &path, signal).await {
        return Ok(EntryManifest::Linked {
            via: LinkedVia::File,
        });
    }
    if !files.exists(&path, signal).await {
        return Ok(EntryManifest::None);
    }
    Ok(match read_json(files, &path, signal).await? {
        JsonRead::Value { value } => EntryManifest::Manifest { dir, value },
        JsonRead::Problem { problem, .. } => EntryManifest::Unparsed { dir, problem },
    })
}

fn file_link() -> String {
    format!(
        "{ENTRY_MANIFEST} is a symlink or is not a regular file, so it was not validated. Install reads it anyway. Validate it separately."
    )
}

fn path_link(source: &str) -> String {
    format!(
        "Local source \"{source}\" is or traverses a symlink, so {ENTRY_MANIFEST} was not read — validation never follows one. Install dereferences symlinks that stay inside the marketplace, so this entry still loads. Validate the real path separately."
    )
}

fn prefix_of(index: usize) -> String {
    format!("plugins[{index}] plugin.json → ")
}

/// What an entry's checks need beside its manifest.
struct EntryOptions<'a> {
    official: bool,
    source: &'a str,
    entry_name: Option<&'a str>,
    signal: Option<&'a Signal>,
}

/// The reports of one entry's own manifest, prefixed with the entry as the oracle does.
async fn entry_issues(
    files: &dyn PluginFiles,
    index: usize,
    manifest: &EntryManifest,
    options: &EntryOptions<'_>,
) -> Vec<ValidationIssue> {
    let prefix = prefix_of(index);
    let (dir, value) = match manifest {
        EntryManifest::None => return Vec::new(),
        EntryManifest::Linked { via } => {
            let message = match via {
                LinkedVia::File => file_link(),
                LinkedVia::Path => path_link(options.source),
            };
            let at = format!("plugins[{index}].source");
            return vec![warning_in(MARKETPLACE_FILE, &at, &message)];
        }
        EntryManifest::NotADirectory { dir } => {
            let message = format!(
                "A path component of {} is not a directory, so the file cannot be read. The entry will fail to load at install time.",
                child_of(dir, ENTRY_MANIFEST)
            );
            return vec![error_in(
                MARKETPLACE_FILE,
                &format!("{prefix}file"),
                &message,
            )];
        }
        EntryManifest::Unparsed { dir, problem } => {
            let cross_check = format!(
                "Could not parse {} for version cross-check: {problem}",
                child_of(dir, ENTRY_MANIFEST)
            );
            return vec![
                warning_in(
                    MARKETPLACE_FILE,
                    &format!("plugins[{index}].source"),
                    &cross_check,
                ),
                error_in(
                    MARKETPLACE_FILE,
                    &format!("{prefix}json"),
                    &invalid_json_syntax(problem),
                ),
            ];
        }
        EntryManifest::Manifest { dir, value } => (dir, value),
    };
    let checks = check_plugin_manifest(
        value,
        &ManifestOptions {
            official: Some(options.official),
            context: Some(NameContext::Entry),
            entry_name: options.entry_name.map(str::to_owned),
        },
    );
    let site = ClaimSite {
        file: MARKETPLACE_FILE,
        dir: Some(dir),
        signal: options.signal,
    };
    let claimed = claim_issues(files, &checks.claims, &site).await;
    let mut issues = in_file(MARKETPLACE_FILE, &checks.findings, &prefix);
    issues.extend(claimed.into_iter().map(|issue| ValidationIssue {
        path: format!("{prefix}{}", issue.path),
        ..issue
    }));
    issues
}

/// The entries of the file, each with the manifest its local folder holds.
async fn read_entry_manifests<'a>(
    files: &'a dyn PluginFiles,
    raw: &'a JsValue,
    signal: Option<&'a Signal>,
) -> Result<(&'a [JsValue], Vec<EntryManifest>, Vec<Option<String>>), PortFailure> {
    let entries = raw
        .as_object()
        .and_then(|raw| raw.get("plugins")?.as_array())
        .map_or(&[][..], Vec::as_slice);
    let root = raw.as_object().and_then(|raw| {
        raw.get("metadata")?
            .as_object()?
            .get("pluginRoot")?
            .as_str()
    });
    let dirs: Vec<Option<String>> = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| local_dir(entry, index, root))
        .collect();
    let reads: Vec<BoxFuture<'_, Result<EntryManifest, PortFailure>>> = dirs
        .iter()
        .map(|dir| -> BoxFuture<'_, Result<EntryManifest, PortFailure>> {
            Box::pin(read_entry_manifest(files, dir.clone(), signal))
        })
        .collect();
    let manifests = promise_all(reads)
        .await
        .into_iter()
        .collect::<Result<_, _>>()?;
    Ok((entries, manifests, dirs))
}

/// `claude plugin validate` on a marketplace folder: its `marketplace.json` and its local entries.
///
/// # Errors
///
/// A file the host refused to read.
pub async fn validate_marketplace_folder(
    files: &dyn PluginFiles,
    signal: Option<&Signal>,
) -> Result<MarketplaceFolder, PortFailure> {
    let raw = match read_json(files, MARKETPLACE_FILE, signal).await? {
        JsonRead::Problem { problem, .. } => {
            let message = invalid_json_syntax(&problem);
            return Ok(MarketplaceFolder {
                issues: vec![error_in(MARKETPLACE_FILE, "json", &message)],
                official: false,
            });
        }
        JsonRead::Value { value } => value,
    };
    let (entries, manifests, dirs) = read_entry_manifests(files, &raw, signal).await?;
    let found = manifests
        .iter()
        .enumerate()
        .filter_map(|(index, manifest)| {
            let EntryManifest::Manifest { value, .. } = manifest else {
                return None;
            };
            Some((u32::try_from(index).unwrap_or(u32::MAX), value.clone()))
        })
        .collect();
    let context = MarketplaceContext {
        plugin_manifests: Some(Map { entries: found }),
        ..MarketplaceContext::default()
    };
    let own: Vec<ValidationIssue> = validate_marketplace(&raw, &context, EntryReader::Default)
        .into_iter()
        .map(dotted)
        .collect();
    let name = raw.get("name").and_then(JsValue::as_str);
    let official = raw.is_object() && name.is_some_and(|name| OFFICIAL_NAMES.contains(&name));
    let mut nested = Vec::new();
    for (index, manifest) in manifests.iter().enumerate() {
        if broken_entry(&own, index) {
            continue;
        }
        let entry = entries.get(index);
        let options = EntryOptions {
            official,
            source: text_of(entry, "source").unwrap_or(""),
            entry_name: text_of(entry, "name"),
            signal,
        };
        nested.extend(entry_issues(files, index, manifest, &options).await);
        let dir = dirs.get(index).and_then(Option::as_deref);
        nested.extend(entry_hooks_issues(files, dir, manifest, signal).await);
    }
    Ok(MarketplaceFolder {
        issues: own.into_iter().chain(nested).collect(),
        official,
    })
}

#[cfg(test)]
mod tests;
