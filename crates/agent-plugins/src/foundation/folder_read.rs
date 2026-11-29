//! Ported from `src/foundation/folder-read.ts` at sha256:f0e6d798b646, held to its vectors.
//!
//! A file of a scope folder read through the host's port, for the skills and the agents scans.
//! A port may refuse a file with a [`PortFailure`] (over a size limit, text that is not UTF-8, a
//! file that changed while it was read): the scan skips that file with a warning that carries the
//! port's message and goes on (judgment, spec/judgments.md, "metadata-first catalog"). A cancelled
//! scan is a future the host drops (docs/RUST.md, "Cancellation"), so it never turns into a quiet
//! partial answer.

use serde::Serialize;

use crate::format::issues::{PluginIssue, warning};
use crate::ports::folder_scan::ScanFolder;
use crate::ports::{PortFailure, Signal};

/// A file's text, or why it was skipped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TextRead {
    /// `None` when the file is absent or the port refused it (then `issue` says why).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Why the port refused it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<PluginIssue>,
}

/// `path` of `folder` read.
pub async fn read_text_of(
    folder: &dyn ScanFolder,
    path: &str,
    signal: Option<&Signal>,
) -> TextRead {
    match folder.files().read_text(path, signal).await {
        Ok(text) => TextRead { text, issue: None },
        Err(PortFailure { message, .. }) => TextRead {
            text: None,
            issue: Some(warning(
                &folder.host_path(path),
                &format!("cannot be read: {message}; skipped"),
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::future::ready;
    use std::sync::Arc;

    use super::read_text_of;
    use crate::format::issues::warning;
    use crate::ports::files::{DirectoryEntry, FileStat, PluginFiles, TextFileReader};
    use crate::ports::folder_scan::ScanFolder;
    use crate::ports::{BoxFuture, PortFailure, Signal, now};

    /// A folder whose port refuses every file.
    struct Refusing;

    impl TextFileReader for Refusing {
        fn read_text<'a>(
            &'a self,
            _: &'a str,
            _: Option<&'a Signal>,
        ) -> BoxFuture<'a, Result<Option<String>, PortFailure>> {
            Box::pin(ready(Err(PortFailure {
                failure: "too-large".to_owned(),
                message: "over 1 MB".to_owned(),
            })))
        }
    }

    impl PluginFiles for Refusing {
        fn read_bytes<'a>(
            &'a self,
            _: &'a str,
            _: Option<&'a Signal>,
        ) -> BoxFuture<'a, Option<Vec<u8>>> {
            Box::pin(ready(None))
        }
        fn list<'a>(
            &'a self,
            _: &'a str,
            _: Option<&'a Signal>,
        ) -> BoxFuture<'a, Option<Vec<DirectoryEntry>>> {
            Box::pin(ready(None))
        }
        fn stat<'a>(
            &'a self,
            _: &'a str,
            _: Option<&'a Signal>,
        ) -> BoxFuture<'a, Option<FileStat>> {
            Box::pin(ready(None))
        }
        fn exists<'a>(&'a self, _: &'a str, _: Option<&'a Signal>) -> BoxFuture<'a, bool> {
            Box::pin(ready(false))
        }
    }

    impl ScanFolder for Refusing {
        fn dir(&self) -> String {
            "/h/.claude".to_owned()
        }
        fn files(&self) -> Arc<dyn PluginFiles> {
            Arc::new(Self)
        }
        fn host_path(&self, relative_path: &str) -> String {
            format!("/h/.claude/{relative_path}")
        }
        fn canonical_path<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Option<String>> {
            Box::pin(ready(None))
        }
    }

    #[test]
    fn a_refused_file_is_skipped_with_the_ports_message() {
        let read = now(read_text_of(&Refusing, "skills/a/SKILL.md", None)).unwrap();
        assert_eq!(read.text, None);
        let expected = warning(
            "/h/.claude/skills/a/SKILL.md",
            "cannot be read: over 1 MB; skipped",
        );
        assert_eq!(read.issue, Some(expected));
    }
}
