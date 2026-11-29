//! One selected handler's run, before it is read: its context, the guard that keeps a cancelled
//! hook from starting, and the facts of how it ran.

use serde::Deserialize;

use super::{Planned, Selected};
use crate::hooks::dispatch::config::{DispatchConfig, DispatchRequest};
use crate::hooks::env_file::files::HookEnvFiles;
use crate::hooks::handlers::context::RunContext;
use crate::hooks::handlers::registry::{HandlerRun, RunOf, run_handler};
use crate::hooks::handlers::timeouts::{TimedEntry, TimeoutPlan, handler_timeout_ms};
use crate::hooks::run_facts::{FactsEntry, FactsRun, RunTiming, run_facts_of, started_at};
use crate::hooks::verdict::interpret::{Pending, RawRun};
use crate::js::value::to_js_value;
use crate::js::{JsObject, JsValue};

fn context_of<'a>(
    config: &'a DispatchConfig,
    request: &DispatchRequest,
    timeouts: &TimeoutPlan,
    input: String,
) -> RunContext<'a> {
    let options = &config.run_options;
    RunContext {
        ports: &config.run_ports,
        input,
        cwd: request.session_string("cwd"),
        start_directory: options.start_directory.clone(),
        temp_directory: options.temp_directory.clone(),
        windows: config.windows,
        default_shell: config.default_shell,
        user_config_of: options.user_config_of.as_deref(),
        timeouts: *timeouts,
        session_id: request
            .session
            .get("sessionId")
            .and_then(JsValue::as_str)
            .map(str::to_owned),
        process_id: options.process_id,
        effort: request
            .session
            .get("effort")
            .and_then(|effort| effort.get("level"))
            .and_then(JsValue::as_str)
            .map(str::to_owned),
        hipaa: options.hipaa,
        settings_env: options.settings_env.clone(),
        env_files: config
            .env_files
            .as_deref()
            .map(|files| files as &dyn HookEnvFiles),
        check_plugin_directory: options.check_plugin_directory,
        http_policy: options.http_policy.clone(),
        signal: request.signal.clone(),
    }
}

/// One handler's run. "you cancel the hooks at once": a hook not started when the signal fired (one
/// waiting for a slot among the prompt and agent hooks) does not start. A port that fails is a hook
/// that could not run, read through the failure table like any other (judgment,
/// spec/judgments.md).
async fn run_guarded(entry: &JsValue, context: &RunContext<'_>, aborted: bool) -> HandlerRun {
    if aborted {
        return cancelled();
    }
    match run_handler(entry, context).await {
        Ok(run) => run,
        Err(failure) => run_of(&[
            ("kind", JsValue::from("not-started")),
            (
                "message",
                JsValue::from(format!("Hook could not run: {}", failure.message)),
            ),
        ]),
    }
}

fn run_of(members: &[(&str, JsValue)]) -> HandlerRun {
    let run = members
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    HandlerRun {
        run: RunOf::Data(JsValue::Object(run)),
        issues: Vec::new(),
    }
}

fn cancelled() -> HandlerRun {
    run_of(&[("kind", JsValue::from("cancelled"))])
}

/// What one run came to before it is read.
pub(super) struct Ran {
    pub run: RawRun,
    pub issues: Vec<JsValue>,
    pub timeout_ms: Option<f64>,
    pub facts: JsValue,
}

/// The run as the verdict reads it. A background run's process runs in its future, which the
/// dispatch hands to the host in the outcome's `background` (the host drives it at once).
fn raw_run_of(run: RunOf) -> RawRun {
    match run {
        RunOf::Background(done) => RawRun::Background {
            done: Pending(done),
        },
        RunOf::Data(run) => RawRun::deserialize(run).unwrap_or(RawRun::NotStarted {
            message: "Hook could not run: its run could not be read".to_owned(),
        }),
    }
}

/// The run's kind and exit code, as its facts read them.
fn facts_run_of(run: &RunOf) -> Option<FactsRun> {
    match run {
        RunOf::Background(_) => FactsRun::deserialize(JsValue::Object(JsObject::from_iter([(
            "kind".to_owned(),
            JsValue::from("background"),
        )])))
        .ok(),
        RunOf::Data(run) => FactsRun::deserialize(run.clone()).ok(),
    }
}

pub(super) async fn run_one(
    config: &DispatchConfig,
    request: &DispatchRequest,
    planned: &Planned,
    timing: (&TimeoutPlan, Option<String>),
    (one, text): (&Selected, String),
) -> Ran {
    let (timeouts, matched_value) = timing;
    let clock = config.run_ports.clock.as_deref();
    let started = started_at(clock);
    let result = if planned.plan.cancel {
        cancelled()
    } else {
        let context = context_of(config, request, timeouts, text);
        run_guarded(&one.entry, &context, request.signal.is_aborted()).await
    };
    let timeout_ms = TimedEntry::deserialize(one.entry.clone())
        .ok()
        .and_then(|timed| handler_timeout_ms(&timed, timeouts));
    let entry = FactsEntry::deserialize(one.entry.clone()).ok();
    let facts = match (entry, facts_run_of(&result.run)) {
        (Some(entry), Some(run)) => {
            let timing = RunTiming {
                clock,
                started,
                timeout_ms,
                matched_value,
            };
            to_js_value(&run_facts_of(&entry, &run, &timing)).unwrap_or_default()
        }
        _ => JsValue::default(),
    };
    Ran {
        run: raw_run_of(result.run),
        issues: result.issues,
        timeout_ms,
        facts,
    }
}
