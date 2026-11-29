//! Ported from `src/loading/resolve/shell-guard.ts` at sha256:ff9ea8b32e8d, held to its vectors.
//!
//! A field whose value is passed to a shell refuses `${user_config.*}` (plugins/manifest-reference.md,
//! "Fields that run through a shell"): "A component that references it in one of these fields fails
//! with an error instead of running, because the field's value is passed to a shell that would
//! re-parse the substituted value". The check reads the template, never a value, so it fires even
//! when nothing is configured yet (errors.md, "Plugin command references user_config in a shell
//! command"). Each surface has its own guard (its message and context); this file holds the
//! `headersHelper` guard and the one check every surface calls.

use serde::Deserialize;

use super::shell_guard_hook::{HookGuard, HookGuardContext};
use super::shell_guard_monitor::{MonitorGuard, MonitorGuardContext};
use super::user_config::references_user_config;
use crate::format::issues::{PluginIssue, error};

/// A surface's guard: the documented message of the surface, quoted from errors.md.
pub trait ShellGuard<Context>: Send + Sync {
    /// The message for a template that references `${user_config.*}`.
    fn message(&self, context: &Context) -> String;
}

impl ShellGuard<HookGuardContext> for HookGuard {
    fn message(&self, context: &HookGuardContext) -> String {
        Self::message(self, context)
    }
}

impl ShellGuard<MonitorGuardContext> for MonitorGuard {
    fn message(&self, context: &MonitorGuardContext) -> String {
        Self::message(self, context)
    }
}

/// What the `headersHelper` message names.
#[derive(Clone, Debug, Deserialize)]
pub struct HeadersHelperContext {
    /// The MCP server's name.
    pub server: String,
}

/// An MCP `headersHelper`, which runs through a shell (mcp.md, "dynamic headers").
#[derive(Debug)]
pub struct HeadersHelperGuard;

impl HeadersHelperGuard {
    /// The documented message of the surface.
    #[must_use]
    pub fn message(&self, context: &HeadersHelperContext) -> String {
        let server = &context.server;
        format!(
            "headersHelper for MCP server '{server}' references ${{user_config.*}}. The substituted value would be passed to a shell; read the value inside the helper script instead (e.g. from an env var set in the server's \"env\" block)."
        )
    }
}

impl ShellGuard<HeadersHelperContext> for HeadersHelperGuard {
    fn message(&self, context: &HeadersHelperContext) -> String {
        Self::message(self, context)
    }
}

/// The guard of an MCP `headersHelper`.
pub const HEADERS_HELPER_GUARD: HeadersHelperGuard = HeadersHelperGuard;

/// The error for a template that references `${user_config.*}`, or `None` when it does not; the
/// guard is asked for its message only then.
#[must_use]
pub fn reject_user_config_in_shell<Context>(
    guard: &dyn ShellGuard<Context>,
    template: &str,
    context: &Context,
    path: &str,
) -> Option<PluginIssue> {
    if !references_user_config(template) {
        return None;
    }
    Some(error(path, &guard.message(context)))
}
