//! Ported from `src/ports/scratch-files.ts` at sha256:f89696b1d8b7, held to its vectors.
//! Files the crate hands to the model instead of a text too long to show, such as a hook output
//! over its cap.

use super::{BoxFuture, PortFailure, Signal};

/// Where the host keeps such files.
pub trait ScratchFiles: Send + Sync {
    /// Writes `content` under a name built from `name` and answers its host path; `signal` ends
    /// the write. A write that did not happen is its failure (the TypeScript's port rejects), and
    /// the text is cut instead.
    fn write<'a>(
        &'a self,
        name: &'a str,
        content: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Result<String, PortFailure>>;
}
