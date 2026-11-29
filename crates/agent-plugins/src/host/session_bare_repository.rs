//! Ported from `src/host/session-bare-repository.ts` at sha256:82a511c43cb3, held to its vectors.
//!
//! Whether the closest repository at or above the working directory looks bare (§4.8.5 item 3), as
//! a skill's expansion asks it: the request's answer when the host gave one, else read through the
//! host's `FolderScan` port, only for a body that can hold a `!` command.

use crate::ports::Signal;
use crate::ports::folder_scan::FolderScan;
use crate::skills::bare_repository::looks_like_bare_repository;

async fn looks_bare_at(folders: &dyn FolderScan, cwd: &str, signal: &Signal) -> bool {
    let chain = folders.repository(cwd, Some(signal)).await;
    for directory in chain.directories {
        // Sequential on purpose: the nearest folder that answers decides, the rest are not read.
        let entries = match folders.open(&directory, Some(signal)).await {
            Some(folder) => folder.files().list(".", Some(signal)).await,
            None => None,
        }
        .unwrap_or_default();
        if entries.iter().any(|entry| entry.name == ".git") {
            return false;
        }
        if looks_like_bare_repository(&entries) {
            return true;
        }
    }
    false
}

/// Where the answer is read: the host's folders, the working directory and the skill's body.
pub struct Where<'a> {
    /// The host's folders; absent, nothing is read.
    pub folders: Option<&'a dyn FolderScan>,
    /// The working directory.
    pub cwd: &'a str,
    /// The skill's body as its file holds it now.
    pub body: &'a str,
}

/// The request's `bareRepository` when given; else, for a body with a `!`, whether the closest
/// repository looks bare; else `None`.
pub async fn bare_repository_for(
    given: Option<bool>,
    signal: &Signal,
    at: Where<'_>,
) -> Option<bool> {
    if given.is_some() {
        return given;
    }
    let folders = at.folders?;
    if !at.body.contains('!') {
        return None;
    }
    Some(looks_bare_at(folders, at.cwd, signal).await)
}
