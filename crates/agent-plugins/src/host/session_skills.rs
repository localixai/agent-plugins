//! Ported from `src/host/session-skills.ts` at sha256:821c3a77afa2, held to its vectors.
//!
//! The session's part of the skills that must outlive a turn: the path-scoped skills a touched file
//! activated (skills.md, frontmatter reference, `paths`), kept in the session's core
//! (`SessionCore::activated`) for its life, so every turn's view shares them. The folder reads are
//! `session_folders`, the expansion `session_skill_expand`.

use std::sync::PoisonError;

use serde::Deserialize;

use super::session_core::SessionCore;
use crate::rules::types::Platform;
use crate::skills::path_gate::{PathGateOptions, SkillPaths, skill_activates_for};

/// A path-scoped skill as `activate` reads it: its listed command and its `paths`.
#[derive(Debug, Deserialize)]
pub struct Activatable {
    /// The listed command.
    pub command: String,
    /// The skill's `paths`.
    pub paths: Vec<String>,
}

/// The file Claude read or edited, and where the session stands.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Touched {
    /// The file.
    pub path: String,
    /// The session's working directory.
    pub cwd: String,
    /// The host's path flavour.
    pub platform: Platform,
    /// The main conversation's working directory, which the patterns stay relative to (§4.7.3).
    pub primary_working_directory: String,
}

/// Marks the path-scoped skills `path` activates; the ones it activated now.
///
/// # Errors
///
/// A pattern the path gate cannot read, as `skillActivatesFor` throws it.
pub fn activate(
    core: &SessionCore,
    entries: Vec<Activatable>,
    touched: &Touched,
) -> Result<Vec<String>, String> {
    let options = PathGateOptions {
        platform: Some(touched.platform),
        primary_working_directory: Some(touched.primary_working_directory.clone()),
    };
    let mut known = core
        .activated
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut fresh = Vec::new();
    for Activatable { command, paths } in entries {
        if paths.is_empty() || known.contains(&command) {
            continue;
        }
        if skill_activates_for(&SkillPaths { paths }, &touched.path, &touched.cwd, &options)? {
            fresh.push(command);
        }
    }
    known.extend(fresh.iter().cloned());
    Ok(fresh)
}

/// The skills a touched file activated so far, in the order they were.
pub fn activated(core: &SessionCore) -> Vec<String> {
    core.activated
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}
