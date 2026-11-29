//! Ported from `src/loading/declared-shape.ts` at sha256:4843ae977852, held to its vectors.
//!
//! What a manifest path of each kind must be (plugins/manifest-reference.md, "Path-only fields":
//! "`agents` entries must be `.md` files, and `skills` entries must be directories. The other three
//! accept a directory or a file"; `commands` takes a flat file or a directory). The message of the
//! mismatch, or `None` when the path is the right shape. The wording is the kit's (judgment).

use super::walk::ListedKind;
use crate::format::messages::{agents_entry_not_file, skills_entry_not_directory};
use crate::ports::files::FileStat;

/// A path of any shape is right.
const fn either(_: &FileStat, _: &str) -> Option<String> {
    None
}

/// The message of a path of `kind` that is the wrong shape (`DECLARED_SHAPE[kind](stat, written)`).
#[must_use]
pub fn declared_shape(kind: ListedKind, stat: &FileStat, written: &str) -> Option<String> {
    match kind {
        ListedKind::Skills => (!stat.is_directory).then(|| skills_entry_not_directory(written)),
        ListedKind::Agents => stat.is_directory.then(|| agents_entry_not_file(written)),
        ListedKind::Commands
        | ListedKind::OutputStyles
        | ListedKind::Workflows
        | ListedKind::Themes => either(stat, written),
    }
}
