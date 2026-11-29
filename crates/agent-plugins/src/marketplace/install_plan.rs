//! Ported from `src/marketplace/install-plan.ts` at sha256:501b9719b8f1, held to its vectors.
//!
//! Installing a marketplace plugin as two pure steps (plugins/loading.md, "Find plugins on disk",
//! "In-place and copied plugins", "Cleanup of previous versions"; plugins/marketplace-reference.md,
//! "Copy mode and link mode"): what to fetch and how it will be installed, then, once the host has
//! fetched it and the version is known, where it goes and what `installed_plugins.json` becomes.
//! The kit moves nothing; the host runs the fetch, the copy or the links and writes the file.

use serde::{Deserialize, Serialize};

use super::fetch_plan::plan_given;
use super::install_mode::{
    Decided, InstallDecision, InstallOrigin, ModeInput, decide_install_mode,
};
use super::install_scopes::InstallScope;
use super::installed_plugins::{InstallRecord, InstalledRecords};
use super::orphan_cleanup::dirs_to_orphan;
use super::store_layout::StoreLayout;
use super::submodules::MarketplaceSourceKind;
use super::types::{FetchPlan, FetchPlanContext};
use super::version_resolution::PluginVersion;
use crate::format::config_directory::Join;
use crate::format::issues::{PluginIssue, error};
use crate::format::marketplace::entry_display::{WithInvalid, invalid_entry_message};
use crate::format::marketplace::types::PluginSource;
use crate::format::path_text::PathPlatform;
use crate::js::JsValue;
use crate::js::value::to_js_value;

mod finish;
use finish::{link_problem, links_of, no_change, place_of, record_of, same_install};

/// What `planInstallStart` answers.
#[derive(Clone, Debug, Serialize)]
pub struct InstallStart {
    /// What to fetch; `None` when the source is refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fetch: Option<FetchPlan>,
    /// How the plugin will be installed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<InstallDecision>,
    /// Why it may not be.
    pub issues: Vec<PluginIssue>,
}

/// What `planInstallStart` is given.
#[derive(Clone, Debug, Deserialize)]
pub struct InstallStartInput {
    /// The entry's source, as the marketplace wrote it.
    pub source: JsValue,
    /// `marketplaceOrigin` is how the marketplace the plugin is listed in was added.
    pub fetch: FetchPlanContext,
    /// The entry's `invalid` problems (spec §15.5.3, J15.15): the install fails and fetches nothing.
    #[serde(default)]
    pub invalid: Option<Vec<String>>,
}

/// A marketplace kind as its name, as `InstallOrigin` reads it.
fn kind_name(kind: MarketplaceSourceKind) -> Option<String> {
    to_js_value(&kind).ok()?.as_str().map(str::to_owned)
}

/// Before the fetch: its plan and how the plugin will be installed. A refusal of either is an issue and plans nothing.
///
/// # Errors
///
/// The thrown message when `source` is of a known kind but not a valid source of it.
pub fn plan_install_start(input: &InstallStartInput) -> Result<InstallStart, String> {
    let refused = invalid_entry_message(&WithInvalid {
        invalid: input.invalid.clone(),
    });
    if let Some(refused) = refused {
        return Ok(InstallStart {
            fetch: None,
            decision: None,
            issues: vec![error("source", &refused)],
        });
    }
    let planned = plan_given(&input.source, &input.fetch)?;
    let Some(plan) = planned.plan else {
        return Ok(InstallStart {
            fetch: None,
            decision: None,
            issues: planned.issues,
        });
    };
    let source =
        PluginSource::deserialize(input.source.clone()).map_err(|cause| cause.to_string())?;
    let decided = decide_install_mode(&ModeInput {
        origin: InstallOrigin::Marketplace {
            marketplace: input
                .fetch
                .marketplace_origin
                .as_ref()
                .and_then(|origin| kind_name(origin.kind)),
            source,
        },
        platform: input.fetch.platform,
        printed: None,
    });
    Ok(match decided {
        Decided::Issue(issue) => InstallStart {
            fetch: None,
            decision: None,
            issues: vec![issue],
        },
        Decided::Decision(decision) => InstallStart {
            fetch: Some(plan),
            decision: Some(decision),
            issues: Vec::new(),
        },
    })
}

/// A link of a link-mode cache entry: one per top-level entry of the printed directory.
#[derive(Clone, Debug, Serialize)]
pub struct CacheLink {
    /// The entry's name inside the cache directory.
    pub name: String,
    /// What it links to: that entry of the printed directory.
    pub target: String,
}

/// What `planInstallFinish` is given.
pub struct InstallFinish<'a, J> {
    /// The plugin's name.
    pub name: String,
    /// The marketplace it is listed in.
    pub marketplace: String,
    /// How it is installed.
    pub decision: InstallDecision,
    /// Its version.
    pub version: PluginVersion,
    /// The store's layout.
    pub layout: &'a StoreLayout<J>,
    /// The host's path join, for the targets of the links.
    pub join: &'a dyn Join,
    /// Whose path rules apply.
    pub platform: PathPlatform,
    /// The scope it is installed in.
    pub scope: InstallScope,
    /// The folder of a `project` or `local` install.
    pub project_path: Option<String>,
    /// Where a plugin loaded in place lies, or the directory a `command` source printed.
    pub source_directory: Option<String>,
    /// The top-level names of the printed directory, for link mode.
    pub top_level: Option<Vec<String>>,
    /// The commit a git-sourced plugin was installed at.
    pub git_commit_sha: Option<String>,
    /// The records now in `installed_plugins.json`.
    pub existing: InstalledRecords,
    /// The time of the install, as the text the file records (the kit reads no clock).
    pub at: String,
}

/// What `planInstallFinish` answers.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallFinished {
    /// The folder a copy is committed to, or a link-mode entry is filled in; `None` for a plugin loaded in place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// The host copies the fetched files into `destination`; false for link mode, which copies nothing, and for a plugin loaded in place.
    pub copy: bool,
    /// The links of a link-mode entry.
    pub links: Vec<CacheLink>,
    /// Link mode: "Keep the directory in place". The links point into this directory, so it must stay where it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub must_stay_at: Option<String>,
    /// The record of this install.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<InstallRecord>,
    /// The records to write; `existing` when nothing could be planned.
    pub records: InstalledRecords,
    /// The version directories the update left behind: write `.orphaned_at` into each.
    pub orphaned: Vec<String>,
    /// Why nothing could be planned.
    pub issues: Vec<PluginIssue>,
}

/// After the fetch: the cache folder and the record. An update puts the new record in the old one's
/// place and orphans the version folder it leaves behind, "so a session that already loaded the old
/// version keeps running"; a folder outside the cache (a plugin loaded in place) is never marked,
/// since a sweep would delete the user's own files. Link mode copies nothing: it links each
/// top-level entry of the printed directory, which `mustStayAt` says must stay where it is.
pub fn plan_install_finish<J: Join>(input: &InstallFinish<'_, J>) -> InstallFinished {
    let place = match place_of(input) {
        Ok(place) => place,
        Err(issue) => return no_change(input, vec![issue]),
    };
    if let Some(refused) = link_problem(input) {
        return no_change(input, vec![refused]);
    }
    let id = format!("{}@{}", input.name, input.marketplace);
    let before = input.existing.get(&id).cloned().unwrap_or_default();
    // `one !== replaced`: the record found is the one at its index.
    let replaced_at = before.iter().position(|one| same_install(one, input));
    let replaced = replaced_at.and_then(|at| before.get(at));
    let record = record_of(input, place.install_path, replaced);
    let mut kept: Vec<InstallRecord> = before
        .iter()
        .enumerate()
        .filter(|(at, _)| Some(*at) != replaced_at)
        .map(|(_, one)| one.clone())
        .collect();
    kept.push(record.clone());
    let mut records = input.existing.clone();
    records.insert(id, kept);
    let links = links_of(input);
    let remaining: Vec<InstallRecord> = records.values().flatten().cloned().collect();
    let removed = replaced.map(std::slice::from_ref).unwrap_or_default();
    let orphaned = dirs_to_orphan(removed, &remaining, input.layout);
    let printed = input.source_directory.clone();
    InstallFinished {
        destination: input.decision.cached.then_some(place.version_dir),
        copy: input.decision.cached && !input.decision.linked,
        links,
        must_stay_at: printed.filter(|_| input.decision.linked),
        record: Some(record),
        records,
        orphaned,
        issues: Vec::new(),
    }
}

crate::registry::exports! {
    "marketplace/install-plan" {
        "planInstallStart" => fallible |input: InstallStartInput| plan_install_start(&input);
    }
}
