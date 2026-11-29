//! A read of a session's folders: what it is asked for (the ports, the scan context under the
//! live policy) and what it answers.

use std::sync::Arc;

use serde::Serialize;

use super::super::session_directories::SessionDirectories;
use super::super::state::HostState;
use crate::format::config_directory::CONFIG_DIR_VARIABLE;
use crate::format::issues::PluginIssue;
use crate::foundation::scope_folders::{ScopeContext, ScopeRequest};
use crate::js::JsValue;
use crate::ports::Signal;
use crate::ports::environment::Environment;
use crate::ports::folder_scan::FolderScan;
use crate::ports::locations::Locations;
use crate::settings::customization::sources::loads;
use crate::skills::scan::locations::{ScanContext, ScanRequest};
use crate::skills::scan::scan_types::{ScanOutcome, SkillsDirectoryPlugin};

/// What a read of the folders found.
#[derive(Clone, Debug, Default, Serialize)]
pub struct SkillsReload {
    /// A name refused, a link that leads nowhere, a frontmatter that does not read.
    pub issues: Vec<PluginIssue>,
    /// The skills folders to watch for changes, those that exist (skills.md, "Edit a skill during a session").
    pub watch: Vec<String>,
    /// The skill folders that are also plugins, unless the settings stop skills-directory plugins
    /// (`strictPluginOnlyCustomization`, `strictKnownMarketplaces`, `blockedMarketplaces`:
    /// plugins/loading.md, "Skills-directory plugins blocked by managed settings"); the host loads
    /// them with `FolderScan.open` and `loadPlugin`. The folder's `SKILL.md` is a plain skill either
    /// way, listed unless skills are locked.
    pub plugins: Vec<SkillsDirectoryPlugin>,
}

/// The ports a read goes through: the host's folders (absent when it gave none), and the
/// session's locations and environment (`portsOf`), which give the home and `CLAUDE_CONFIG_DIR`.
#[derive(Clone)]
pub struct ScanPorts<'a> {
    /// The host's folders; absent, nothing is read.
    pub folders: Option<Arc<dyn FolderScan>>,
    /// The session's locations.
    pub locations: &'a dyn Locations,
    /// The session's environment.
    pub environment: &'a dyn Environment,
}

pub(super) const NOT_WIRED: &str = "the host gave no folder-scan port, so no personal, project, managed or added-directory skill is read";

/// The warning while the folders are still to read (`createFirstRead('skills', 'reloadSkills')`).
pub(super) const UNREAD: &str =
    "the skills folders have not been read yet: call reloadSkills() before listing them";

/// What a scan is asked for now: the live directories, and the sources
/// `strictPluginOnlyCustomization` lets load.
pub(super) fn scan_context_of(
    state: &HostState,
    directories: &SessionDirectories,
    ports: &ScanPorts<'_>,
    signal: &Signal,
) -> Option<ScanContext> {
    let folders = Arc::clone(ports.folders.as_ref()?);
    let request = ScopeRequest {
        home: ports.locations.home_dir(),
        cwd: directories.cwd(),
        added_directories: Some(directories.added()),
        config_dir: ports.environment.get(CONFIG_DIR_VARIABLE),
    };
    let locked = state.customization.locked.clone();
    let allows = move |origin: &str| loads(&locked, "skills", &JsValue::from(origin));
    Some(ScanContext {
        scope: ScopeContext {
            folders,
            request: ScanRequest {
                scope: request,
                nested_directories: None,
            },
            signal: Some(signal.clone()),
            extra_scope_folders: state.options.extra_scope_folders.clone(),
        },
        allows: Some(Arc::new(allows)),
    })
}

/// The skill folders that are also plugins, unless the settings stop skills-directory plugins.
pub(super) fn reload_of(
    state: &HostState,
    outcome: ScanOutcome,
    extra: Vec<PluginIssue>,
) -> SkillsReload {
    SkillsReload {
        issues: extra.into_iter().chain(outcome.issues).collect(),
        watch: outcome.watch,
        plugins: if state.customization.skills_dir_admitted {
            outcome.plugins
        } else {
            vec![]
        },
    }
}
