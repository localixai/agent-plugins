//! Ported from `src/marketplace/header-helper.ts` at sha256:bdb8f7e32e4c, held to its vectors.
//!
//! Running a `headersHelper` command (plugins/host-marketplace.md, "Write the headersHelper
//! command", "When Claude Code skips a headersHelper command or drops its output"): through the
//! `CommandRunner` port, from the configuration directory, under 10 seconds, printing one JSON
//! object of header names and string values. A command that fails means the fetch or download it
//! was run for does not happen: a `PluginIssue`; a runner that fails itself is its `PortFailure`.
//!
//! The cache of runs (`helperCache`) is the host's: it keeps runs still in flight, so concurrent
//! downloads on one origin share one run. The core asks it through [`HelperCache`].

use serde::{Deserialize, Serialize};

use super::command_source::shells;
use super::header_map::normalize_headers;
use super::header_policy::{HeaderLayer, strips_credentials};
use super::types::{CommandShell, ResolvedHeaders};
use crate::format::config_directory::{CONFIG_DIR_VARIABLE, JoinPath, config_directory_of};
use crate::format::credential_env::without_credentials;
use crate::format::helper_headers::{HelperHeadersProblem, HelperHeadersRead, read_helper_headers};
use crate::format::issues::{PluginIssue, error};
use crate::format::marketplace::plugin_source_kinds::command_text_issues;
use crate::format::path_text::PathPlatform;
use crate::js::number_to_string;
use crate::ports::command_runner::{CommandResult, CommandRun, CommandRunner};
use crate::ports::environment::Environment;
use crate::ports::locations::Locations;
use crate::ports::{BoxFuture, PortFailure, Signal};

/// The host's ports a run needs (`HeadersHelperPorts`).
#[derive(Clone, Copy)]
pub struct HeadersHelperPorts<'a> {
    /// Runs the command with `cwd` the configuration directory. Claude Code has that directory by
    /// the time a command runs, a missing one made at startup (oracle 2.1.322, spec/judgments.md),
    /// so a host whose configuration directory may not exist yet creates it before it runs the
    /// command.
    pub runner: &'a dyn CommandRunner,
    /// The environment the command inherits, less the credential variables for a command that was not the user's own.
    pub environment: &'a dyn Environment,
    /// `homeDir()` and `joinPath` find the configuration directory (`~/.claude`) when `CLAUDE_CONFIG_DIR` is unset.
    pub locations: &'a dyn Locations,
}

/// `Pick<HeadersSetting, 'platform'>`.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct HelperSetting {
    /// The host's platform.
    pub platform: PathPlatform,
}

/// The headers a command printed, or why there are none (`ResolvedHeaders | PluginIssue`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum HelperOutcome {
    /// Why the fetch or download does not happen.
    Issue(PluginIssue),
    /// The headers.
    Resolved(ResolvedHeaders),
}

const HELPER_TIMEOUT_MS: f64 = 10_000.0;

fn problem(message: &str) -> PluginIssue {
    error("headersHelper", message)
}

/// "The working directory is the configuration directory, which is `~/.claude` or `CLAUDE_CONFIG_DIR`."
fn config_directory(ports: &HeadersHelperPorts<'_>) -> String {
    let home = ports.locations.home_dir();
    let config_dir = ports.environment.get(CONFIG_DIR_VARIABLE);
    config_directory_of(&home, config_dir.as_deref(), &JoinPath(ports.locations))
}

fn run_issue(result: &CommandResult) -> Option<PluginIssue> {
    if let Some(start_error) = &result.start_error {
        return Some(problem(&format!(
            "The headersHelper command could not be run: {start_error}"
        )));
    }
    if result.timed_out {
        return Some(problem(&format!(
            "The headersHelper command ran longer than {} seconds",
            number_to_string(HELPER_TIMEOUT_MS / 1000.0)
        )));
    }
    if result.exit_code != Some(0) {
        return Some(problem("The headersHelper command did not exit 0"));
    }
    None
}

/// "Print one JSON object of header names and string values on stdout."
fn read_headers(stdout: &str) -> HelperOutcome {
    match read_helper_headers(stdout) {
        HelperHeadersRead::Problem { problem: why } => HelperOutcome::Issue(problem(match why {
            HelperHeadersProblem::NotAnObject => {
                "The headersHelper command did not print a JSON object"
            }
            HelperHeadersProblem::NonStringValue => {
                "The headersHelper command printed a header whose value is not a string"
            }
        })),
        HelperHeadersRead::Headers { headers } => HelperOutcome::Resolved(ResolvedHeaders {
            headers: normalize_headers(&headers),
        }),
    }
}

/// Runs the layer's command and reads what it printed; a layer without a command prints no headers.
/// A runner that fails itself is its failure: the package does not catch it.
pub async fn run_headers_helper(
    layer: &HeaderLayer,
    ports: &HeadersHelperPorts<'_>,
    setting: HelperSetting,
    signal: &Signal,
) -> Result<HelperOutcome, PortFailure> {
    let Some(command) = layer.headers_helper.as_deref() else {
        return Ok(HelperOutcome::Resolved(ResolvedHeaders::default()));
    };
    if let Some(refused) = command_text_issues(command, "headersHelper")
        .into_iter()
        .next()
    {
        return Ok(HelperOutcome::Issue(refused));
    }
    let inherited = ports.environment.snapshot();
    let mut env = if strips_credentials(layer) {
        without_credentials(&inherited)
    } else {
        inherited
    };
    env.extend(layer.variables.clone());
    let shell = if setting.platform == PathPlatform::Windows {
        CommandShell::Cmd
    } else {
        CommandShell::Sh
    };
    let result = ports
        .runner
        .run(CommandRun {
            spec: shells(shell, command),
            cwd: config_directory(ports),
            env,
            stdin: None,
            timeout_ms: Some(HELPER_TIMEOUT_MS),
            merge_stderr: None,
            signal: signal.clone(),
        })
        .await?;
    Ok(run_issue(&result).map_or_else(|| read_headers(&result.stdout), HelperOutcome::Issue))
}

/// A cache of command runs (`HelperCache`): the run of `produce` for this layer's command, reused
/// for up to 60 seconds when the place allows; a failure is never kept.
pub trait HelperCache: Send + Sync {
    /// The run for `layer`: a kept one, or `produce`'s.
    fn remember<'a>(
        &'a self,
        layer: &'a HeaderLayer,
        produce: Produce<'a>,
    ) -> BoxFuture<'a, Result<HelperOutcome, PortFailure>>;
}

/// The run a cache may make: `runHeadersHelper` of one layer with the ports it was asked with.
pub struct Produce<'a> {
    layer: HeaderLayer,
    ports: HeadersHelperPorts<'a>,
    setting: HelperSetting,
    signal: Signal,
}

impl<'a> Produce<'a> {
    /// The run of `layer` with `ports`.
    #[must_use]
    pub const fn new(
        layer: HeaderLayer,
        ports: HeadersHelperPorts<'a>,
        setting: HelperSetting,
        signal: Signal,
    ) -> Self {
        Self {
            layer,
            ports,
            setting,
            signal,
        }
    }

    /// Runs the command.
    pub async fn run(&self) -> Result<HelperOutcome, PortFailure> {
        run_headers_helper(&self.layer, &self.ports, self.setting, &self.signal).await
    }
}
