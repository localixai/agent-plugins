//! Ported from `src/skills/bare-repository.ts` at sha256:d907366304b1, held to its vectors.
//!
//! Whether a folder looks like a bare Git repository (skills.md, "Permission checks on injected
//! commands", §4.8.5 item 3).

use crate::ports::files::DirectoryEntry;

/// Whether a folder looks like a bare Git repository (skills.md, "Permission checks on injected
/// commands", §4.8.5 item 3): it holds a `HEAD` file directly beside `refs` or `commondir`. The
/// host lists the closest repository folder at or above the working directory and passes the
/// answer as `bareRepository` of the expand request.
#[must_use]
pub fn looks_like_bare_repository(entries: &[DirectoryEntry]) -> bool {
    let head = entries
        .iter()
        .any(|entry| entry.name == "HEAD" && entry.is_file);
    head && entries
        .iter()
        .any(|entry| entry.name == "refs" || entry.name == "commondir")
}

crate::registry::exports! {
    "skills/bare-repository" {
        "looksLikeBareRepository" => ok |entries: Vec<DirectoryEntry>| looks_like_bare_repository(&entries);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, is_file: bool) -> DirectoryEntry {
        DirectoryEntry {
            name: name.to_owned(),
            is_file,
            is_directory: !is_file,
        }
    }

    #[test]
    fn a_head_file_beside_refs_looks_bare() {
        assert!(looks_like_bare_repository(&[
            entry("HEAD", true),
            entry("refs", false)
        ]));
        assert!(!looks_like_bare_repository(&[
            entry("HEAD", false),
            entry("refs", false)
        ]));
        assert!(!looks_like_bare_repository(&[entry("HEAD", true)]));
    }
}
