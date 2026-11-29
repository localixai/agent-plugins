//! Ported from `src/host/session-folders.ts` at sha256:d0b7d8fdb553, held to its vectors.
//!
//! The skills and commands of the folders (skills.md, "Choose where skills load"): the managed
//! directory, the personal folder, the project and its parents, the added directories, the skills
//! below the working directory a file was touched in, and the skills synced from claude.ai. The
//! session reads them through the host's `FolderScan` port when it is asked to (`reloadSkills`, the
//! `/reload-skills` of Claude Code), when Claude touches a file below the working directory, and when
//! the directories change (`/add-dir`, `/cd`).
//!
//! What the reads found is kept in `FolderSkills`: the scanned entries, the nested directories,
//! whether the first read is done (`createFirstRead`) and the resolution's memo
//! (`session-folder-resolution`, keyed by the state and the taken commands' data). The caller runs
//! the reads one after the other, as the TypeScript's queue does.

use std::sync::{Arc, Mutex, PoisonError};

use indexmap::IndexSet;

use super::session_content::taken_commands;
use super::session_directories::SessionDirectories;
use super::session_folder_resolution::{FolderResolution, resolve_folder_entries};
use super::state::HostState;
use crate::format::issues::{PluginIssue, warning};
use crate::ports::PortFailure;
use crate::ports::Signal;
use crate::ports::locations::Locations;
use crate::skills::scan::locations::ScanScope;
use crate::skills::scan::names::is_strictly_below;
use crate::skills::scan::nested::scan_nested;
use crate::skills::scan::resolve::{ResolveFolderOptions, Taken};
use crate::skills::scan::scan::{scan_folders, scan_scope};
use crate::skills::scan::scan_types::ScannedEntry;

mod scan;

use scan::{NOT_WIRED, UNREAD, reload_of, scan_context_of};
pub use scan::{ScanPorts, SkillsReload};

/// The resolution last answered and what it was made from.
struct Memo {
    state: Arc<HostState>,
    taken: Vec<String>,
}

#[derive(Default)]
struct Folders {
    root: Vec<ScannedEntry>,
    nested: Vec<ScannedEntry>,
    nested_directories: IndexSet<String>,
    read: bool,
    memo: Option<Memo>,
}

/// A session's folder skills. `taken` lists the commands the host's own options already use
/// (`SessionOptions.takenCommands`); the plugins' and the host skills' are added at each read
/// (`session_content::taken_commands`), which only a synced skill's short name yields to.
pub struct FolderSkills {
    directories: Arc<SessionDirectories>,
    taken: Vec<String>,
    state: Mutex<Folders>,
}

impl FolderSkills {
    fn with<R>(&self, body: impl FnOnce(&mut Folders) -> R) -> R {
        body(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The nested directories still to read: one that was added with `/add-dir` is read as an
    /// added directory.
    fn nested_bases(&self) -> Vec<String> {
        let added = self.directories.added();
        self.with(|folders| {
            folders
                .nested_directories
                .iter()
                .filter(|directory| !added.contains(directory))
                .cloned()
                .collect()
        })
    }

    /// Reads every folder again (`reloadSkills`).
    ///
    /// # Errors
    ///
    /// A file the host refused to read.
    pub async fn reload(
        &self,
        state: &HostState,
        ports: &ScanPorts<'_>,
        signal: &Signal,
    ) -> Result<SkillsReload, PortFailure> {
        let Some(scan) = scan_context_of(state, &self.directories, ports, signal) else {
            return Ok(SkillsReload {
                issues: vec![warning("skills", NOT_WIRED)],
                ..SkillsReload::default()
            });
        };
        let outcome = scan_folders(&scan).await?;
        let mut again = scan.clone();
        again.scope.request.nested_directories = Some(self.nested_bases());
        let again = scan_scope(&again, ScanScope::Nested).await?;
        self.with(|folders| {
            folders.root.clone_from(&outcome.entries);
            folders.nested = again.entries;
            folders.memo = None;
            folders.read = true;
        });
        Ok(reload_of(state, outcome, again.issues))
    }

    /// The resolution of what the last read listed, or `None` while it is the one last answered:
    /// the same state and the same taken commands.
    pub fn resolved(
        &self,
        state: Arc<HostState>,
        locations: &dyn Locations,
        host: &[String],
    ) -> Option<FolderResolution> {
        let taken = taken_commands(&state, locations, &self.taken, host);
        let options = ResolveFolderOptions {
            cwd: self.directories.cwd(),
            added_directories: Some(self.directories.added()),
            taken: Some(Taken::List(taken.clone())),
        };
        self.with(|folders| {
            let same = folders
                .memo
                .as_ref()
                .is_some_and(|memo| Arc::ptr_eq(&memo.state, &state) && memo.taken == taken);
            if same {
                return None;
            }
            let scanned: Vec<ScannedEntry> = folders
                .root
                .iter()
                .chain(&folders.nested)
                .cloned()
                .collect();
            let resolution =
                resolve_folder_entries(&scanned, &state.customization.locked, &options);
            folders.memo = Some(Memo { state, taken });
            Some(resolution)
        })
    }

    /// The warning while the folders are still to read; none without a folder port (`wired`).
    #[must_use]
    pub fn issues(&self, wired: bool) -> Vec<PluginIssue> {
        if !wired || self.with(|folders| folders.read) {
            return vec![];
        }
        vec![warning("skills", UNREAD)]
    }

    /// Claude touched `path`: the skills below the working directory it activates are read.
    ///
    /// # Errors
    ///
    /// A file the host refused to read.
    pub async fn touch(
        &self,
        state: &HostState,
        ports: &ScanPorts<'_>,
        path: &str,
        signal: &Signal,
    ) -> Result<SkillsReload, PortFailure> {
        let Some(scan) = scan_context_of(state, &self.directories, ports, signal) else {
            return Ok(SkillsReload::default());
        };
        let added = self.directories.added();
        let loaded: Vec<String> = self.with(|folders| {
            let mut loaded = folders.nested_directories.clone();
            loaded.extend(added);
            loaded.into_iter().collect()
        });
        let found = scan_nested(&scan, path, &loaded).await?;
        self.with(|folders| {
            folders
                .nested_directories
                .extend(found.directories.iter().cloned());
            folders.nested.extend(found.outcome.entries.iter().cloned());
            folders.memo = None;
        });
        Ok(reload_of(state, found.outcome, vec![]))
    }

    /// `/add-dir`: the directory is added and every folder read again.
    ///
    /// # Errors
    ///
    /// A file the host refused to read.
    pub async fn add_directory(
        &self,
        state: &HostState,
        ports: &ScanPorts<'_>,
        path: String,
        signal: &Signal,
    ) -> Result<SkillsReload, PortFailure> {
        self.with(|folders| folders.nested_directories.shift_remove(&path));
        self.directories.add(path);
        self.reload(state, ports, signal).await
    }

    /// `/cd`: the working directory moves and every folder is read again. Judgment
    /// (spec/judgments.md): the nested directories below the new directory stay, the rest are
    /// project folders of the new chain or outside it.
    ///
    /// # Errors
    ///
    /// A file the host refused to read.
    pub async fn move_to(
        &self,
        state: &HostState,
        ports: &ScanPorts<'_>,
        cwd: String,
        signal: &Signal,
    ) -> Result<SkillsReload, PortFailure> {
        self.with(|folders| {
            folders
                .nested_directories
                .retain(|directory| is_strictly_below(&cwd, directory));
        });
        self.directories.move_to(cwd);
        self.reload(state, ports, signal).await
    }
}

/// A session's folder skills over its directories.
#[must_use]
pub fn create_folder_skills(
    directories: Arc<SessionDirectories>,
    taken: Option<Vec<String>>,
) -> FolderSkills {
    FolderSkills {
        directories,
        taken: taken.unwrap_or_default(),
        state: Mutex::new(Folders::default()),
    }
}
