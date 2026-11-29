//! Ported from `src/settings/managed/ports.ts` at sha256:a4c5bf19f248, held to its vectors.
//!
//! The one effect the managed sources need beyond the shared ports: asking whether a regular file is
//! at a path, within a time budget (settings-reference.md, "Helper failures": "Claude Code checks for
//! the file before starting the helper, within the same `timeoutMs` budget, so an unresponsive
//! network mount can cause the run to fail"). Running the helper itself is the shared `CommandRunner`.

use indexmap::IndexMap;

use crate::ports::clock::Clock;
use crate::ports::command_runner::CommandRunner;
use crate::ports::{BoxFuture, Signal};

/// What the probe answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Probed {
    /// A regular file is at `path`.
    pub regular_file: bool,
    /// The answer did not come within `budget_ms`.
    pub timed_out: bool,
}

/// Whether a regular file is at a path, within a time budget.
pub trait HelperFileProbe: Send + Sync {
    /// `regular_file`: a regular file is at `path`. `timed_out`: the answer did not come within
    /// `budget_ms`.
    fn check<'a>(
        &'a self,
        path: &'a str,
        budget_ms: f64,
        signal: &'a Signal,
    ) -> BoxFuture<'a, Probed>;
}

/// What a host hands to run a helper.
pub struct HelperHost<'a> {
    /// The shared command runner.
    pub runner: &'a dyn CommandRunner,
    /// The file probe.
    pub probe: &'a dyn HelperFileProbe,
    /// The clock.
    pub clock: &'a dyn Clock,
    /// The environment Claude Code was launched with, before any settings `env` applies: "The
    /// helper's environment takes nothing from the `env` of user settings or `--settings`; what it
    /// needs comes from the managed `env` or the launching shell" (spec §14.2.5 item 3, 2.1.323).
    /// `CLAUDE_CODE_VERSION` is added.
    pub env: IndexMap<String, String>,
    /// The `env` of the managed settings, whose values replace the shell's for the helper.
    pub managed_env: Option<IndexMap<String, String>>,
    /// The folder it runs in.
    pub cwd: String,
    /// The Claude Code version the helper is told in `CLAUDE_CODE_VERSION`.
    pub version: String,
}
