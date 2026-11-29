//! Ported from `src/hooks/handlers/context.ts` at sha256:b698a59e1542, held to its vectors.
//! What a handler needs to run (`RunPorts`, `RunContext`), and the runs it hands back: a command's
//! run, and one moved to the background (`hooks/handlers/command/async.rs`).

use std::fmt;
use std::sync::Arc;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::remote::http_policy::HttpHookPolicy;
use super::status::StartObserver;
use super::timeouts::TimeoutPlan;
use crate::hooks::env_file::files::HookEnvFiles;
use crate::loading::resolve::user_config::ResolvedUserConfig;
use crate::ports::clock::Clock;
use crate::ports::command_runner::{CommandRunner, ShellKind};
use crate::ports::environment::Environment;
use crate::ports::http_client::HttpClient;
use crate::ports::locations::Locations;
use crate::ports::mcp_caller::McpCaller;
use crate::ports::model_runner::ModelRunner;
use crate::ports::{BoxFuture, PortFailure, Signal};

/// A run that ended: the exit code and what the process wrote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitedRun {
    /// The exit code.
    pub exit_code: i32,
    /// What it wrote to standard output.
    pub stdout: String,
    /// What it wrote to standard error.
    pub stderr: String,
    /// The hook's own process ended while a process it started still held its stdout or stderr
    /// open (hooks.md, "Hooks that start a background process"): the capture is suspect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_held_open: Option<bool>,
}

/// A run that ended another way. `timed-out` discards the output ("Claude Code cancels a hook
/// that reaches its timeout, discarding the hook's output"); `not-started` is a program that did
/// not start (a missing script); `cancelled` is a process killed by the session (an abort).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum ForegroundRun {
    /// It exited.
    #[serde(rename = "exited")]
    Exited(ExitedRun),
    /// It reached its timeout.
    #[serde(rename = "timed-out")]
    TimedOut,
    /// It did not start.
    #[serde(rename = "not-started")]
    NotStarted {
        /// Why.
        message: String,
    },
    /// The session killed it.
    #[serde(rename = "cancelled")]
    Cancelled,
}

/// What a background hook reports once its process ends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundResult {
    /// How the run ended.
    pub run: ForegroundRun,
    /// `asyncRewake` only: the text that wakes Claude, the stderr (stdout when stderr is empty)
    /// of a run that exited with code 2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake: Option<String>,
}

/// A hook running in the background: the engine goes on, and reads `done` when it settles. The
/// process starts when the host first polls `done`.
pub struct BackgroundRun {
    /// What it reports once its process ends, or the runner's failure.
    pub done: BoxFuture<'static, BackgroundDone>,
}

impl fmt::Debug for BackgroundRun {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("BackgroundRun")
    }
}

/// What a background run settles with: its result, or the failure of the runner that lost it.
pub type BackgroundDone = Result<BackgroundResult, PortFailure>;

/// The ports a run uses (`RunPorts`); a host passes the ones its handlers need.
#[derive(Clone)]
pub struct RunPorts {
    /// Runs a command hook's process.
    pub runner: Arc<dyn CommandRunner>,
    /// Where the host's directories are.
    pub locations: Arc<dyn Locations>,
    /// The host's environment variables.
    pub environment: Arc<dyn Environment>,
    /// Told when a hook starts.
    pub observer: Option<Arc<dyn StartObserver>>,
    /// `http` hooks (hooks.md, "HTTP hook fields"); a hook of a type whose port is absent does not
    /// run.
    pub http: Option<Arc<dyn HttpClient>>,
    /// `mcp_tool` hooks (hooks.md, "MCP tool hook fields").
    pub mcp: Option<Arc<dyn McpCaller>>,
    /// `prompt` and `agent` hooks (hooks.md, "Prompt-based hooks" and "Agent-based hooks").
    pub models: Option<Arc<dyn ModelRunner>>,
    /// Time: an `mcp_tool` hook subtracts the time it waited for its server from the timeout of
    /// the call, so the wait and the call share one `timeout`. Without it the call keeps the whole
    /// one.
    pub clock: Option<Arc<dyn Clock>>,
}

impl fmt::Debug for RunPorts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("RunPorts")
    }
}

/// The saved options of a plugin, for `${user_config.*}` and `CLAUDE_PLUGIN_OPTION_<KEY>`
/// (`userConfigOf`).
pub type UserConfigOf = dyn Fn(&str) -> ResolvedUserConfig + Send + Sync;

/// What a handler needs to run (`RunContext`).
#[derive(Clone)]
pub struct RunContext<'a> {
    /// The ports.
    pub ports: &'a RunPorts,
    /// The JSON a command hook reads on stdin (`serializeHookInput`).
    pub input: String,
    /// Where Claude is working now (`cwd` of the input).
    pub cwd: String,
    /// The directory the session started in: the first fallback when `cwd` is gone.
    pub start_directory: Option<String>,
    /// The system temp directory: the last fallback. The kit cannot name it (L3); the host does.
    pub temp_directory: Option<String>,
    /// The host is Windows: its paths come back with backslashes.
    pub windows: bool,
    /// What a hook with no `shell` field runs in: `bash`, or `powershell` on Windows without Git
    /// Bash. The kit cannot tell which (hooks.md, "Exec form and shell form"), the host says.
    pub default_shell: ShellKind,
    /// The saved options of a plugin.
    pub user_config_of: Option<&'a UserConfigOf>,
    /// What the event adds to the timeouts.
    pub timeouts: TimeoutPlan,
    /// The session this hook fires in: `CLAUDE_CODE_SESSION_ID` is its id in every command hook's
    /// environment, the `session_id` of the input (env-vars.md).
    pub session_id: Option<String>,
    /// The host process's id, exported as `CLAUDE_PID` (env-vars.md); absent, the variable is not
    /// set.
    pub process_id: Option<f64>,
    /// The effort level of the input's `effort` (hooks.md: "`$CLAUDE_EFFORT` holds the same
    /// level").
    pub effort: Option<String>,
    /// The HIPAA configuration applies: no Anthropic credential reaches a hook
    /// (`subprocessEnvironment`).
    pub hipaa: Option<bool>,
    /// The variables of the settings files' `env` blocks (`resolveSettingsEnv`), which every hook
    /// process inherits in place of what the shell exported (env-vars.md, "Precedence").
    pub settings_env: Option<IndexMap<String, String>>,
    /// Where `CLAUDE_ENV_FILE` points for the events that have one (hooks.md, "Persist environment
    /// variables").
    pub env_files: Option<&'a dyn HookEnvFiles>,
    /// A plugin's command hook whose plugin directory is gone does not run and reports `Failed to
    /// run: Plugin directory does not exist` (plugins/troubleshooting.md). The engine turns it on
    /// unless the host sets `checkPluginDirectories: false`.
    pub check_plugin_directory: Option<bool>,
    /// The merged `allowedHttpHookUrls` and `httpHookAllowedEnvVars`: the top level covers every
    /// hook but those of managed settings, `managed` covers those (J12.18); unset: no limit.
    pub http_policy: Option<HttpHookPolicy>,
    /// The session's abort.
    pub signal: Signal,
}

impl fmt::Debug for RunContext<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RunContext")
            .field("cwd", &self.cwd)
            .finish_non_exhaustive()
    }
}
