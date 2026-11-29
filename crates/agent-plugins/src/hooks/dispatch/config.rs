//! What the host fixes once for its dispatches (`DispatchConfig` of `src/hooks/dispatch.ts`) and
//! what one dispatch is asked (`DispatchRequest` of `src/hooks/outcome.ts`), as the engine holds
//! them: the host's ports, and its options as the run context reads them.

use std::fmt;
use std::sync::Arc;

use indexmap::IndexMap;
use serde::Deserialize;

use crate::hooks::contracts::ModelCatalog;
use crate::hooks::env_file::files::EnvFiles;
use crate::hooks::handlers::context::{RunPorts, UserConfigOf};
use crate::hooks::handlers::remote::http_policy::HttpHookPolicy;
use crate::hooks::interrupt::UserInterrupt;
use crate::hooks::output::merge::TaggedOutput;
use crate::hooks::output::stage::OutputStage;
use crate::hooks::select::if_guard::IfEvaluator;
use crate::hooks::verdict::stop_block_cap::{CapWhere, StopBlockCap};
use crate::hooks::verdict::types::{HookObserver, MergedOutput};
use crate::js::value::to_js_value;
use crate::js::{JsObject, JsValue};
use crate::ports::Signal;
use crate::ports::command_runner::ShellKind;
use crate::ports::scratch_files::ScratchFiles;

/// One dispatch's request (`DispatchRequest`).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DispatchRequest {
    /// The event.
    pub event: String,
    /// Its facts.
    #[serde(default)]
    pub facts: JsValue,
    /// The session (`HookSession`), as the host gave it.
    #[serde(default)]
    pub session: JsValue,
    /// The session's abort.
    #[serde(skip)]
    pub signal: Signal,
    /// The key the user pressed while a tool ran.
    #[serde(default)]
    pub interrupt: Option<UserInterrupt>,
    /// What completed a task, for `TaskCompleted`.
    #[serde(default)]
    pub task_completed_by: Option<String>,
    /// `PostToolUse` only: the call failed, and `facts.tool_response` is its error text. Only the
    /// hooks of managed settings run (hooks.md, "PostToolUse", 2.1.330: they "also run after some
    /// failed calls"; Agent Plugins Extended J7.215). Which failed calls is the host's;
    /// `PostToolUseFailure` still fires for the same failure.
    #[serde(default)]
    pub failed_call: Option<bool>,
    /// `PreToolUse` only: Code Mode's code made the call (code-mode.md, "Tool call refused by a
    /// hook"; Agent Plugins Extended §7.6.11.4, J7.213). A hook that times out, or an agent hook
    /// that ends without a decision, refuses the call with `the hook did not finish` unless
    /// `onFailure` is set. `UserPromptSubmit`: the prompt is the output of Code Mode's code. No
    /// `UserPromptSubmit` hook runs on it, managed ones included, and the outcome lets it through
    /// (code-mode.md, "Move a check from a `UserPromptSubmit` hook"; Agent Plugins Extended
    /// §7.6.11.3 item 4).
    #[serde(default)]
    pub from_code: Option<bool>,
    /// `SubagentStart` and `SubagentStop` only: the subagent is the built-in `web-fetch` agent.
    /// Only the hooks of managed settings run (Agent Plugins Extended §7.5.18, §7.5.19, §7.6.3
    /// item 8, §5.12.1).
    #[serde(default)]
    pub web_fetch_agent: Option<bool>,
    /// `PostToolUse` only: the session is a Cowork cloud session. A hook's `updatedToolOutput` for
    /// `AskUserQuestion` or `ExitPlanMode` is then ignored (Agent Plugins Extended §7.5.13).
    #[serde(default)]
    pub cowork_cloud: Option<bool>,
}

impl DispatchRequest {
    /// A member of the session, as given.
    #[must_use]
    pub fn session_text(&self, name: &str) -> JsValue {
        self.session.get(name).cloned().unwrap_or_default()
    }

    /// A text member of the session, empty when absent.
    #[must_use]
    pub fn session_string(&self, name: &str) -> String {
        self.session
            .get(name)
            .and_then(JsValue::as_str)
            .unwrap_or_default()
            .to_owned()
    }
}

/// The outputs with their text capped, and why any was cut (`LimitedOutputs`).
#[derive(Debug, Default, Deserialize)]
pub struct Limited {
    /// The outputs, in order.
    pub outputs: Vec<JsObject>,
    /// What capping found.
    #[serde(default)]
    pub issues: Vec<JsValue>,
}

/// What the host sets about its machine, as each run context carries it (`HookEngineOptions`).
#[derive(Clone, Default)]
pub struct RunOptions {
    /// The directory the session started in.
    pub start_directory: Option<String>,
    /// The system temp directory.
    pub temp_directory: Option<String>,
    /// The host process's id.
    pub process_id: Option<f64>,
    /// The HIPAA configuration applies.
    pub hipaa: Option<bool>,
    /// The variables of the settings files' `env` blocks.
    pub settings_env: Option<IndexMap<String, String>>,
    /// The saved options of a plugin.
    pub user_config_of: Option<Arc<UserConfigOf>>,
    /// The merged `allowedHttpHookUrls` and `httpHookAllowedEnvVars`.
    pub http_policy: Option<HttpHookPolicy>,
    /// A plugin hook's directory is checked before it runs.
    pub check_plugin_directory: Option<bool>,
}

/// What the host fixes once (`DispatchConfig`).
#[derive(Clone)]
pub struct DispatchConfig {
    /// The output stage.
    pub output: Arc<dyn OutputStage>,
    /// The ports of a run (`RunPorts`).
    pub run_ports: RunPorts,
    /// The host's observer.
    pub observer: Option<Arc<dyn HookObserver>>,
    /// Reads a handler's `if`.
    pub if_evaluator: Option<Arc<IfEvaluator>>,
    /// Names the canonical model of a model switch.
    pub model_catalog: Option<Arc<dyn ModelCatalog>>,
    /// Windows.
    pub windows: bool,
    /// What a command hook with no `shell` runs in.
    pub default_shell: ShellKind,
    /// The members every run context adds, each only when set.
    pub run_options: RunOptions,
    /// `CLAUDE_ENV_FILE`: the files, and the clearing a `CwdChanged` event does.
    pub env_files: Option<Arc<EnvFiles>>,
    /// The counter of consecutive Stop blocks; without it no cap applies.
    pub stop_cap: Option<Arc<StopBlockCap>>,
    /// Where a background hook's text over the cap is saved.
    pub scratch: Option<Arc<dyn ScratchFiles>>,
}

impl fmt::Debug for DispatchConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DispatchConfig")
            .field("windows", &self.windows)
            .field("default_shell", &self.default_shell)
            .finish_non_exhaustive()
    }
}

impl DispatchConfig {
    /// The output stage's `limit(event, outputs, signal)`.
    pub async fn limit(&self, event: &str, outputs: Vec<JsObject>, signal: &Signal) -> Limited {
        let limited = self.output.limit(event, outputs, signal.clone()).await;
        to_js_value(&limited)
            .ok()
            .and_then(|value| Limited::deserialize(value).ok())
            .unwrap_or_default()
    }

    /// The output stage's `merge(event, outputs, facts)`.
    #[must_use]
    pub fn merge(&self, event: &str, outputs: Vec<JsObject>, facts: &JsValue) -> MergedOutput {
        let tagged = outputs
            .into_iter()
            .filter_map(|output| TaggedOutput::deserialize(JsValue::Object(output)).ok())
            .collect();
        let facts = if facts.is_undefined() {
            JsValue::Object(JsObject::new())
        } else {
            facts.clone()
        };
        self.output.merge(event, tagged, &facts)
    }

    /// The outcome after the Stop cap, when it counts this dispatch.
    pub fn capped(&self, outcome: JsObject, request: &DispatchRequest, capped: bool) -> JsObject {
        let Some(cap) = self.stop_cap.as_ref().filter(|_| capped) else {
            return outcome;
        };
        let at = CapWhere {
            session_id: request.session_string("sessionId"),
            facts: request.facts.clone(),
        };
        cap.apply(outcome, &at, &*self.run_ports.environment)
    }

    /// Starts the Stop count again for the session (and its subagent): Claude called a tool.
    pub fn reset_cap(&self, request: &DispatchRequest) {
        let session_id = request.session_string("sessionId");
        let agent = request
            .session
            .get("agent")
            .and_then(|agent| agent.get("id"))
            .and_then(JsValue::as_str);
        if let Some(cap) = &self.stop_cap {
            cap.reset(&session_id, agent);
        }
    }

    /// Clears the environment files when the event does (`EnvFiles.beforeEvent`).
    pub async fn before_event(&self, event: &str, signal: &Signal) {
        if let Some(files) = &self.env_files {
            files.before_event(event, signal).await;
        }
    }
}
