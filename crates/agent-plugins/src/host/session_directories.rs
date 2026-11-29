//! Ported from `src/host/session-directories.ts` at sha256:0abd77c47d61, held to its vectors.
//!
//! The directories of a live session: the working directory and the directories added with
//! `/add-dir`. `SessionOptions` gives the first values; `/cd` (permissions.md, "Move the session
//! to another directory") and `/add-dir` change them while the session, its hooks and its `once`
//! keys go on. Every part of the session reads them through here, never from the options.

use std::sync::{Mutex, PoisonError};

use serde::Deserialize;

/// The members of `SessionOptions` read here.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryOptions {
    /// The working directory the session starts in.
    #[serde(default)]
    pub cwd: String,
    /// The directories added at launch.
    #[serde(default)]
    pub added_directories: Option<Vec<String>>,
}

#[derive(Debug)]
struct Directories {
    cwd: String,
    added: Vec<String>,
}

/// The directories of one session.
#[derive(Debug)]
pub struct SessionDirectories {
    state: Mutex<Directories>,
}

impl SessionDirectories {
    fn with<R>(&self, body: impl FnOnce(&mut Directories) -> R) -> R {
        body(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The working directory.
    pub fn cwd(&self) -> String {
        self.with(|state| state.cwd.clone())
    }

    /// The added directories, in the order they were added.
    pub fn added(&self) -> Vec<String> {
        self.with(|state| state.added.clone())
    }

    /// `/add-dir`: `false` when the directory was already added or is the working directory.
    pub fn add(&self, path: String) -> bool {
        self.with(|state| {
            if path == state.cwd || state.added.contains(&path) {
                return false;
            }
            state.added.push(path);
            true
        })
    }

    /// `/cd`.
    pub fn move_to(&self, next: String) {
        self.with(|state| state.cwd = next);
    }
}

/// The directories of a session that starts with `options`.
#[must_use]
pub fn create_session_directories(options: &DirectoryOptions) -> SessionDirectories {
    let read = options.clone();
    SessionDirectories {
        state: Mutex::new(Directories {
            cwd: read.cwd,
            added: read.added_directories.unwrap_or_default(),
        }),
    }
}
