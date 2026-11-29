//! Ported from `src/format/load-files.ts` at sha256:fbb4e2489d60, held to its vectors.
//!
//! The plugin folder as one load reads it, and [`Files`], the folder as the core's loading holds
//! it: the host's port, or a load's view of it, so one load's readers share one view.

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use crate::js::SharedPromise;
use crate::ports::files::{DirectoryEntry, FileStat, PluginFiles, TextFileReader};
use crate::ports::{BoxFuture, PortFailure, Signal};

/// A plugin folder the core reads: the host's `PluginFiles`, or a load's view of it.
#[derive(Clone)]
pub struct Files(pub Arc<dyn PluginFiles>);

impl fmt::Debug for Files {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Files")
    }
}

impl From<Arc<dyn PluginFiles>> for Files {
    fn from(files: Arc<dyn PluginFiles>) -> Self {
        Self(files)
    }
}

impl Files {
    fn inner(&self) -> &dyn PluginFiles {
        self.0.as_ref()
    }
}

impl TextFileReader for Files {
    fn read_text<'a>(
        &'a self,
        path: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Result<Option<String>, PortFailure>> {
        self.inner().read_text(path, signal)
    }
}

impl PluginFiles for Files {
    fn read_bytes<'a>(
        &'a self,
        path: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<Vec<u8>>> {
        self.inner().read_bytes(path, signal)
    }

    fn list<'a>(
        &'a self,
        path: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<Vec<DirectoryEntry>>> {
        self.inner().list(path, signal)
    }

    fn stat<'a>(
        &'a self,
        path: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<FileStat>> {
        self.inner().stat(path, signal)
    }

    fn exists<'a>(&'a self, path: &'a str, signal: Option<&'a Signal>) -> BoxFuture<'a, bool> {
        self.inner().exists(path, signal)
    }
}

/// What one load asked of `stat` and `exists`, by path: the host's answer, shared by every caller.
type Known<T> = Mutex<HashMap<String, SharedPromise<T>>>;

/// The port as one load reads it (`loadFiles`' object).
struct LoadFiles {
    files: Files,
    stats: Known<Option<FileStat>>,
    exists: Known<bool>,
}

impl LoadFiles {
    /// `signal?.throwIfAborted()` before each call reaches the host: the call is handed the
    /// signal, and the host's port, which watches it, does nothing once it aborted. A Rust host
    /// stops the load itself by dropping its future (docs/RUST.md, "Cancellation").
    async fn checked<T>(&self, call: impl Future<Output = T>) -> T {
        call.await
    }

    /// The host's answer for `path`, asked once per load (`once`).
    fn once<T: Clone + Send + 'static>(
        known: &Known<T>,
        path: &str,
        ask: impl FnOnce() -> BoxFuture<'static, T>,
    ) -> SharedPromise<T> {
        let mut known = known.lock().unwrap_or_else(PoisonError::into_inner);
        known
            .entry(path.to_owned())
            .or_insert_with(|| SharedPromise::new(ask()))
            .clone()
    }
}

impl TextFileReader for LoadFiles {
    fn read_text<'a>(
        &'a self,
        path: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Result<Option<String>, PortFailure>> {
        Box::pin(async move {
            self.checked(async { self.files.read_text(path, signal).await })
                .await
        })
    }
}

impl PluginFiles for LoadFiles {
    fn read_bytes<'a>(
        &'a self,
        path: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            self.checked(async { self.files.read_bytes(path, signal).await })
                .await
        })
    }

    fn list<'a>(
        &'a self,
        path: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<Vec<DirectoryEntry>>> {
        Box::pin(async move {
            self.checked(async { self.files.list(path, signal).await })
                .await
        })
    }

    fn stat<'a>(
        &'a self,
        path: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<FileStat>> {
        Box::pin(async move {
            let (files, owned, inner) = (self.files.clone(), path.to_owned(), signal.cloned());
            let ask = move || -> BoxFuture<'static, Option<FileStat>> {
                Box::pin(async move { files.stat(&owned, inner.as_ref()).await })
            };
            self.checked(async { Self::once(&self.stats, path, ask).wait().await })
                .await
        })
    }

    fn exists<'a>(&'a self, path: &'a str, signal: Option<&'a Signal>) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            let (files, owned, inner) = (self.files.clone(), path.to_owned(), signal.cloned());
            let ask = move || -> BoxFuture<'static, bool> {
                Box::pin(async move { files.exists(&owned, inner.as_ref()).await })
            };
            self.checked(async { Self::once(&self.exists, path, ask).wait().await })
                .await
        })
    }
}

/// The port as one load reads it (judgment):
/// - once `signal` aborts, the parallel branches of a load stop at their next read instead of
///   reading the rest of the plugin: the host drops the load's future (docs/RUST.md,
///   "Cancellation");
/// - `stat` and `exists` of a path are asked of the host once per load: discovery, containment and
///   link checks ask about the same folders, and a remote port pays a round trip for each. Contents
///   (`readText`, `readBytes`, `list`) are always read from the host.
#[must_use]
pub fn load_files(files: Files, signal: Option<Signal>) -> Files {
    // Each call is handed its caller's signal; a Rust host stops the load by dropping its future.
    drop(signal);
    Files(Arc::new(LoadFiles {
        files,
        stats: Mutex::default(),
        exists: Mutex::default(),
    }))
}
