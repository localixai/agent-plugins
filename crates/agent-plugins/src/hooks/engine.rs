//! Ported from `src/hooks/engine.ts` at sha256:4dadacabf06a, held to its vectors.
//!
//! The engine over the real stages: select, build, run through the ports, read, merge. It is made
//! once with the host's ports, so every dispatch is one call. Each registered handler is dispatched
//! under its serial, the host's number for it, so a `once` claim is told apart by its serial.

use std::sync::Arc;

use indexmap::IndexMap;

use super::contracts::ModelCatalog;
use super::dispatch::config::{DispatchConfig, DispatchRequest, RunOptions};
use super::dispatch::{DispatchOutcome, dispatch_event};
use super::env_file::files::EnvFiles;
use super::handlers::context::{RunPorts, UserConfigOf};
use super::handlers::remote::http_policy::HttpHookPolicy;
use super::output::stage::{OutputStage, OutputStageOptions, create_output_stage};
use super::select::if_guard::IfEvaluator;
use super::select::once::{Claims, OnceClaims};
use super::verdict::stop_block_cap::{StopBlockCap, create_stop_block_cap};
use super::verdict::types::HookObserver;
use crate::js::JsValue;
use crate::ports::clock::Clock;
use crate::ports::command_runner::{CommandRunner, ShellKind};
use crate::ports::environment::Environment;
use crate::ports::http_client::HttpClient;
use crate::ports::locations::Locations;
use crate::ports::mcp_caller::McpCaller;
use crate::ports::model_runner::ModelRunner;
use crate::ports::scratch_files::ScratchFiles;

/// The host's ports (`HookPorts`).
#[derive(Clone)]
pub struct HookPorts {
    /// Runs the command hooks.
    pub commands: Arc<dyn CommandRunner>,
    /// Where the host's directories are.
    pub locations: Arc<dyn Locations>,
    /// The host's environment.
    pub environment: Arc<dyn Environment>,
    /// `http` hooks.
    pub http: Option<Arc<dyn HttpClient>>,
    /// `mcp_tool` hooks.
    pub mcp: Option<Arc<dyn McpCaller>>,
    /// `prompt` and `agent` hooks.
    pub models: Option<Arc<dyn ModelRunner>>,
    /// Where text over the cap is saved.
    pub scratch: Option<Arc<dyn ScratchFiles>>,
    /// Time.
    pub clock: Option<Arc<dyn Clock>>,
    /// Told when a hook starts and finishes.
    pub observer: Option<Arc<dyn HookObserver>>,
    /// Names the canonical model of a model switch.
    pub model_catalog: Option<Arc<dyn ModelCatalog>>,
}

/// What the engine is made with besides its ports (`HookEngineOptions`).
#[derive(Clone, Default)]
pub struct HookEngineOptions {
    /// Reads the JSON output of each hook and merges them; by default the real one over the
    /// ports' scratch (`createOutputStage`).
    pub output: Option<Arc<dyn OutputStage>>,
    /// Reads a handler's `if`; without one a handler with `if` runs and a warning says why.
    pub if_evaluator: Option<Arc<IfEvaluator>>,
    /// Windows.
    pub windows: Option<bool>,
    /// What a command hook with no `shell` runs in; `bash` when absent.
    pub default_shell: Option<ShellKind>,
    /// The directory the session started in.
    pub start_directory: Option<String>,
    /// The system temp directory.
    pub temp_directory: Option<String>,
    /// The saved options of a plugin.
    pub user_config_of: Option<Arc<UserConfigOf>>,
    /// The merged `allowedHttpHookUrls` and `httpHookAllowedEnvVars`.
    pub http_policy: Option<HttpHookPolicy>,
    /// The host process's id.
    pub process_id: Option<f64>,
    /// The HIPAA configuration applies.
    pub hipaa: Option<bool>,
    /// The variables of the settings files' `env` blocks.
    pub settings_env: Option<IndexMap<String, String>>,
    /// `CLAUDE_ENV_FILE` for the events that have one (`createEnvFiles`).
    pub env_files: Option<Arc<EnvFiles>>,
    /// The counter of consecutive Stop blocks; a host that makes engines more often than once for
    /// one registry passes one that outlives them.
    pub stop_cap: Option<Arc<StopBlockCap>>,
    /// The `once` handlers its dispatches hold and spent, passed the same way.
    pub once_claims: Option<Arc<OnceClaims>>,
    /// `false` turns off the check that a plugin hook's directory is still there.
    pub check_plugin_directories: Option<bool>,
}

/// The ports the run stage reads (`runPortsOf`), `commands` as the runner.
fn run_ports_of(ports: &HookPorts) -> RunPorts {
    RunPorts {
        runner: Arc::clone(&ports.commands),
        locations: Arc::clone(&ports.locations),
        environment: Arc::clone(&ports.environment),
        observer: ports
            .observer
            .clone()
            .map(|observer| observer as Arc<dyn super::handlers::status::StartObserver>),
        http: ports.http.clone(),
        mcp: ports.mcp.clone(),
        models: ports.models.clone(),
        clock: ports.clock.clone(),
    }
}

/// What the host sets about its machine, as each run context carries it (`hostOf`).
fn host_of(options: &HookEngineOptions) -> RunOptions {
    RunOptions {
        start_directory: options.start_directory.clone(),
        temp_directory: options.temp_directory.clone(),
        process_id: options.process_id,
        hipaa: (options.hipaa == Some(true)).then_some(true),
        settings_env: options.settings_env.clone(),
        user_config_of: options.user_config_of.clone(),
        http_policy: options.http_policy.clone(),
        check_plugin_directory: (options.check_plugin_directories != Some(false)).then_some(true),
    }
}

/// The engine of `createHookEngine`.
#[derive(Debug)]
pub struct HookEngine {
    /// What its dispatches read.
    config: DispatchConfig,
    /// The `once` handlers its dispatches hold and spent.
    claims: Arc<OnceClaims>,
}

impl HookEngine {
    /// What its dispatches read: a session's dispatch reads it too (`host/session_engine.rs`).
    #[must_use]
    pub const fn config(&self) -> &DispatchConfig {
        &self.config
    }

    /// One dispatch of the registry's `entries`, each under its serial.
    ///
    /// # Errors
    ///
    /// The facts are not an input the event's schema reads, or the `if` evaluator threw.
    pub async fn dispatch(
        &self,
        entries: Vec<(u32, JsValue)>,
        request: DispatchRequest,
    ) -> Result<DispatchOutcome, String> {
        let claims: Arc<dyn Claims> = Arc::clone(&self.claims) as Arc<dyn Claims>;
        dispatch_event(entries, request, &self.config, &claims, true).await
    }
}

/// The engine over the real stages: select, build, run through the ports, read, merge.
#[must_use]
pub fn create_hook_engine(ports: &HookPorts, options: HookEngineOptions) -> HookEngine {
    let output = options.output.clone().unwrap_or_else(|| {
        Arc::new(create_output_stage(OutputStageOptions {
            scratch: ports.scratch.clone(),
        })) as Arc<dyn OutputStage>
    });
    let config = DispatchConfig {
        output,
        run_ports: run_ports_of(ports),
        observer: ports.observer.clone(),
        if_evaluator: options.if_evaluator.clone(),
        model_catalog: ports.model_catalog.clone(),
        windows: options.windows.unwrap_or(false),
        default_shell: options.default_shell.unwrap_or(ShellKind::Bash),
        run_options: host_of(&options),
        env_files: options.env_files.clone(),
        stop_cap: Some(
            options
                .stop_cap
                .clone()
                .unwrap_or_else(|| Arc::new(create_stop_block_cap())),
        ),
        scratch: ports.scratch.clone(),
    };
    HookEngine {
        config,
        claims: options.once_claims.unwrap_or_default(),
    }
}
