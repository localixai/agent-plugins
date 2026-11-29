//! Ported from `src/hooks/handlers/command/env.ts` at sha256:858a509e9fb1, held to its vectors.
//!
//! The environment of a command hook (hooks.md, "Common input fields", "Exec form and shell form"
//! and "Persist environment variables"; env-vars.md; plugins/components.md, "Environment, quoting,
//! and matching MCP tools").
//!
//! - "A hook process inherits the parent environment, apart from the `OTEL_*` exporter variables
//!   that Claude Code removes from every subprocess it spawns". The parent environment is the
//!   host's with the settings files' `env` written over it (env-vars.md, "Precedence"), and with
//!   its credentials removed when `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB` is `1` (`scrub.ts`).
//! - Both forms "export [the path placeholders] as the environment variables `CLAUDE_PROJECT_DIR`,
//!   `CLAUDE_PLUGIN_ROOT`, and `CLAUDE_PLUGIN_DATA`"; a plugin hook also gets
//!   `CLAUDE_PLUGIN_OPTION_<KEY>` for each option.
//! - What Claude Code sets in every subprocess it spawns: `CLAUDECODE` and
//!   `CLAUDE_CODE_CHILD_SESSION` (`1`), `CLAUDE_CODE_SESSION_ID` (the input's `session_id`) and
//!   `CLAUDE_PID` (its own process id).
//! - `CLAUDE_ENV_FILE` on the four events that have one, and only to a hook that runs no
//!   PowerShell; an inherited one never reaches another hook ("Other hook events don't have access
//!   to this variable").
//!
//! Judgment (spec/judgments.md): the exported variables replace an inherited one of the same name,
//! and the `OTEL_` prefix and the `CLAUDE_ENV_FILE` name are matched without regard to case on a
//! Windows host, whose environment names are case-insensitive, and exactly elsewhere.

use indexmap::IndexMap;
use serde::Deserialize;

use super::shell::{HandlerEntry, ShellContext, shell_of};
use super::subprocess_env::{SubprocessEnvironmentInput, SubprocessKind, subprocess_environment};
use crate::hooks::handlers::context::RunContext;
use crate::js::{JsValue, in_key_order};

const ENV_FILE: &str = "CLAUDE_ENV_FILE";

/// The `CLAUDE_ENV_FILE` of this hook: the file of its event, or none.
async fn env_file_variable(entry: &JsValue, context: &RunContext<'_>) -> IndexMap<String, String> {
    let Some(env_files) = context.env_files else {
        return IndexMap::new();
    };
    let handler = HandlerEntry::deserialize(entry.clone()).unwrap_or_default();
    let shell = shell_of(
        &handler,
        &ShellContext {
            default_shell: Some(context.default_shell),
        },
    );
    let event = entry
        .get("event")
        .and_then(JsValue::as_str)
        .unwrap_or_default();
    let env_file = env_files.path_for(event, shell, &context.signal).await;
    env_file
        .map(|path| IndexMap::from([(ENV_FILE.to_owned(), path)]))
        .unwrap_or_default()
}

/// The whole environment the process gets (the port adds nothing and removes nothing);
/// `exported` is what `resolveHookCommand` exports, resolved with the command's own substituter.
pub async fn process_environment(
    entry: &JsValue,
    exported: &IndexMap<String, String>,
    context: &RunContext<'_>,
) -> IndexMap<String, String> {
    let mut environment = subprocess_environment(&SubprocessEnvironmentInput {
        kind: SubprocessKind::Hook,
        environment: context.ports.environment.snapshot(),
        settings_env: context.settings_env.clone(),
        windows: context.windows,
        session_id: context.session_id.clone(),
        process_id: context.process_id,
        effort: context.effort.clone(),
        hipaa: context.hipaa,
    });
    let env_file = env_file_variable(entry, context).await;
    for (name, value) in exported.iter().chain(&env_file) {
        environment.insert(name.clone(), value.clone());
    }
    in_key_order(environment)
}
