//! Part of the port of `src/marketplace/install-plan.ts`: the steps of an install's finish.

use super::{CacheLink, InstallFinish, InstallFinished};
use crate::format::config_directory::Join;
use crate::format::issues::{PluginIssue, error};
use crate::marketplace::command_output::same_path;
use crate::marketplace::installed_plugins::InstallRecord;
use crate::marketplace::version_resolution::is_version_segment;

pub(super) fn problem(message: &str) -> PluginIssue {
    error("source", message)
}

/// The record that this install replaces: the same scope, and for a project or local install the
/// same folder, whatever way the platform spells it (on Windows `C:\work\app` and `c:\work\app`
/// are one folder, and two records of it are what plugins/troubleshooting.md describes).
pub(super) fn same_install<J>(one: &InstallRecord, input: &InstallFinish<'_, J>) -> bool {
    if one.scope != input.scope {
        return false;
    }
    match (&one.project_path, &input.project_path) {
        (Some(one), Some(given)) => same_path(one, given, input.platform),
        (one, given) => one == given,
    }
}

/// A top-level name that cannot be a link in the cache entry: empty, a dot entry, or with a separator.
pub(super) fn unsafe_link_name(name: &str) -> bool {
    name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0')
}

/// Link mode needs the printed directory and what is in it, and names that stay inside the cache entry.
pub(super) fn link_problem<J>(input: &InstallFinish<'_, J>) -> Option<PluginIssue> {
    if !input.decision.linked {
        return None;
    }
    let names = input.top_level.as_deref().unwrap_or_default();
    if input.source_directory.is_none() || names.is_empty() {
        return Some(problem(
            "A link-mode plugin needs the printed directory and its top-level entries",
        ));
    }
    let unsafe_name = names.iter().find(|name| unsafe_link_name(name))?;
    Some(problem(&format!(
        "The printed directory has an entry that cannot be linked into the cache: \"{unsafe_name}\""
    )))
}

/// Where the plugin's files are, as `installed_plugins.json` records it, and the cache folder.
pub(super) struct Place {
    pub(super) version_dir: String,
    pub(super) install_path: String,
}

/// The cache folder (`cache/<marketplace>/<plugin>/<version>/`) and the recorded path, or why they
/// cannot be named. Only a plugin with a folder in the cache needs a version that can name one; a
/// plugin loaded in place is recorded with the directory it lies in (judgment).
pub(super) fn place_of<J: Join>(input: &InstallFinish<'_, J>) -> Result<Place, PluginIssue> {
    let cached = input.decision.cached;
    if cached && !is_version_segment(&input.version.version) {
        return Err(problem(&format!(
            "The version \"{}\" cannot name a folder",
            input.version.version
        )));
    }
    let version_dir =
        input
            .layout
            .version_dir(&input.marketplace, &input.name, &input.version.version);
    if cached {
        let install_path = version_dir.clone();
        return Ok(Place {
            version_dir,
            install_path,
        });
    }
    input.source_directory.clone().map_or_else(
        || {
            Err(problem(
                "A plugin loaded in place needs the directory it lies in",
            ))
        },
        |install_path| {
            Ok(Place {
                version_dir,
                install_path,
            })
        },
    )
}

/// `NO_CHANGE`: what is answered when nothing could be planned.
pub(super) fn no_change<J>(
    input: &InstallFinish<'_, J>,
    issues: Vec<PluginIssue>,
) -> InstallFinished {
    InstallFinished {
        destination: None,
        copy: false,
        links: Vec::new(),
        must_stay_at: None,
        record: None,
        records: input.existing.clone(),
        orphaned: Vec::new(),
        issues,
    }
}

/// The links of a link-mode entry: "a link to each top-level entry of the printed directory".
pub(super) fn links_of<J: Join>(input: &InstallFinish<'_, J>) -> Vec<CacheLink> {
    let Some(printed) = input.source_directory.as_deref() else {
        return Vec::new();
    };
    if !input.decision.linked {
        return Vec::new();
    }
    let mut links = Vec::new();
    for name in input.top_level.as_deref().unwrap_or_default() {
        links.push(CacheLink {
            name: name.clone(),
            target: input.join.join(printed, name),
        });
    }
    links
}

pub(super) fn record_of<J>(
    input: &InstallFinish<'_, J>,
    install_path: String,
    replaced: Option<&InstallRecord>,
) -> InstallRecord {
    InstallRecord {
        scope: input.scope,
        install_path,
        version: input.version.version.clone(),
        installed_at: Some(
            replaced
                .and_then(|one| one.installed_at.clone())
                .unwrap_or_else(|| input.at.clone()),
        ),
        last_updated: Some(input.at.clone()),
        git_commit_sha: input.git_commit_sha.clone(),
        project_path: input.project_path.clone(),
        extra: None,
    }
}
