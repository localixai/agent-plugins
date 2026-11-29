//! Ported from `src/loading/ports.ts` at sha256:5c7553da3d01, held to its vectors.
//!
//! The loading stream's own port (docs/ARCHITECTURE.md, "Ports"): it lives here, not in `ports/`,
//! because the stream owns it.

use crate::ports::{BoxFuture, Signal};

/// Whether the user accepted the workspace trust dialog for a folder (permissions.md, "Project allow
/// rules and workspace trust"). The host keeps the answer (`projects["<path>"].hasTrustDialogAccepted`
/// in `~/.claude.json`, or the session's memory for the home directory); `path` is the key
/// `workspaceTrustKey` names, so the host never decides what a key is. Reading it is an effect: the
/// answer is a future, and a host that cannot read it answers `false`.
pub trait WorkspaceTrust: Send + Sync {
    /// Whether the dialog was accepted for `path`.
    fn is_folder_trusted<'a>(
        &'a self,
        path: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, bool>;
}
