//! Ported from `src/hooks/env-file/ports.ts` at sha256:1fa7aeaeffdb, held to its vectors.
//!
//! The port of `CLAUDE_ENV_FILE` (hooks.md, "Persist environment variables"): the host owns the files,
//! the kit decides which one an event's hooks write and when one is cleared. Two files, because their
//! lifetimes differ: what `SessionStart` and `Setup` hooks write lives the session, and what
//! `CwdChanged` and `FileChanged` hooks write lives "until the next CwdChanged event, when Claude Code
//! clears them".
//!
//! One store serves every session of a host: each call names the session (`sessionId`, the session's
//! `CLAUDE_CODE_SESSION_ID`), because the file is the session's ("the shell commands Claude runs later
//! in the session"). Judgment (spec/judgments.md): the docs describe one session per process; a host
//! that runs many keys the files by the session id, so two sessions never share a file and a resumed
//! session (same id) finds its own again. The store itself (`EnvFileStore`) is the host's
//! interface: the crate declares the kinds, and the trait a host implements.

use serde::{Deserialize, Serialize};

use crate::ports::{BoxFuture, Signal};

/// One of `ENV_FILE_KINDS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EnvFileKind {
    /// What lives the session.
    Session,
    /// What lives until the next `CwdChanged` event.
    Cwd,
}

/// The two files, in the package's order.
pub const ENV_FILE_KINDS: [EnvFileKind; 2] = [EnvFileKind::Session, EnvFileKind::Cwd];

/// The host's files of `CLAUDE_ENV_FILE`, one store for every session.
pub trait EnvFileStore: Send + Sync {
    /// The path of the session's file of one kind: a path a hook's `>> "$CLAUDE_ENV_FILE"` can append
    /// to, its folder made. The same path every call for one session and kind; never another session's.
    fn path<'a>(
        &'a self,
        session_id: &'a str,
        kind: EnvFileKind,
        signal: &'a Signal,
    ) -> BoxFuture<'a, String>;
    /// The text of a file (one of `path`'s, or the script `CLAUDE_ENV_FILE` named at launch); absent when there is none.
    fn read<'a>(&'a self, path: &'a str, signal: &'a Signal) -> BoxFuture<'a, Option<String>>;
    /// Empties the session's file of one kind, as a `CwdChanged` event does.
    fn clear<'a>(
        &'a self,
        session_id: &'a str,
        kind: EnvFileKind,
        signal: &'a Signal,
    ) -> BoxFuture<'a, ()>;
}

crate::registry::exports! {
    "hooks/env-file/ports" {
        "ENV_FILE_KINDS" => ok || ENV_FILE_KINDS;
    }
}
