//! Ported from `src/hooks/dispatch.ts` at sha256:36ea72c57681, held to its vectors.
//!
//! One dispatch: select the handlers, build the input, run them through the ports, read each run,
//! merge the outputs. The TypeScript passed the stages in so each could be tested alone; here the
//! stages are the core's own, but for the output stage a host may give (`HookEngineOptions.output`).

pub mod config;

use std::sync::Arc;

use serde::Deserialize;

use super::assemble::{assemble, idle_outcome, run_facts_of_verdict};
use super::input::build::build_hook_input;
use super::interrupt::{interrupt_plan, with_interrupt};
use super::output::cowork_answers::with_cowork_answers;
use super::output::watch_paths::with_resolved_watch_paths;
use super::run_all::{Planned, Selected, Verdict, run_all};
use super::select::once::Claims;
use super::select::select::{SelectRequest, select_handlers};
use super::verdict::blocked_prompt::with_original_prompt;
use super::verdict::interpret::Delivery;
use super::verdict::stop_block_cap::is_tool_call;
use super::verdict::types::HookNotice;
use crate::hooks::contracts::HookSession;
use crate::hooks::handlers::status::observe;
use crate::js::value::to_js_value;
use crate::js::{JsObject, JsValue};
use config::{DispatchConfig, DispatchRequest};

/// What the merge reads of one verdict (`TaggedOutput`).
fn tagged(verdict: &JsObject) -> JsObject {
    let mut output = JsObject::new();
    output.insert(
        "handler".to_owned(),
        verdict.get("handler").cloned().unwrap_or_default(),
    );
    for name in ["output", "plainText", "stdout"] {
        if let Some(value) = verdict.get(name).filter(|value| !value.is_undefined()) {
            output.insert(name.to_owned(), value.clone());
        }
    }
    if verdict.get("effectsIgnored").and_then(JsValue::as_bool) == Some(true) {
        output.insert("effectsIgnored".to_owned(), JsValue::Bool(true));
    }
    if verdict
        .get("block")
        .is_some_and(|block| !block.is_undefined())
    {
        output.insert("blocked".to_owned(), JsValue::Bool(true));
    }
    output
}

/// What the observer is told of one finished run.
fn finished_info(event: &str, verdict: &JsObject) -> JsObject {
    let mut info = run_facts_of_verdict(verdict);
    info.insert("event".to_owned(), JsValue::from(event));
    let handler_id = verdict.get("handler").and_then(|handler| handler.get("id"));
    info.insert(
        "handlerId".to_owned(),
        handler_id.cloned().unwrap_or_default(),
    );
    info.insert(
        "status".to_owned(),
        verdict.get("status").cloned().unwrap_or_default(),
    );
    if let Some(code) = verdict.get("exitCode").filter(|code| !code.is_undefined()) {
        info.insert("exitCode".to_owned(), code.clone());
    }
    info
}

/// Tells the observer how each run finished and the notice it raised, in order (`observe`).
fn report(config: &DispatchConfig, event: &str, verdicts: &[JsObject]) {
    let Some(observer) = config.observer.as_deref() else {
        return;
    };
    for verdict in verdicts {
        let info = finished_info(event, verdict);
        observe(|| observer.finished(&info));
        let notice = verdict
            .get("notice")
            .and_then(|said| HookNotice::deserialize(said.clone()).ok());
        if let Some(notice) = notice {
            observe(|| observer.notice(&notice));
        }
    }
}

/// "Claude Code writes the sequence only in an interactive session ... In non-interactive mode with
/// the `-p` flag and in the Agent SDK, it ignores the field" (hooks.md, "Emit terminal
/// notifications"). Whether the interface is on screen at that moment is the host's.
fn with_terminal(mut outcome: JsObject, session: &JsValue) -> JsObject {
    let interactive = session.get("interactive").and_then(JsValue::as_bool) == Some(true);
    let empty = outcome
        .get("terminalSequences")
        .and_then(JsValue::as_array)
        .is_none_or(Vec::is_empty);
    if !interactive && !empty {
        outcome.insert("terminalSequences".to_owned(), JsValue::Array(Vec::new()));
    }
    outcome
}

/// "When the `TaskUpdate` tool triggered the event, Claude Code ignores `continue: false`" (hooks.md,
/// "TaskCompleted decision control"); when a teammate's finished turn did, it stops the teammate.
/// With the trigger known the outcome says which; without it `effects.stopCondition` is left to the
/// host.
fn with_task_trigger(mut outcome: JsObject, request: &DispatchRequest) -> JsObject {
    let Some(by) = request.task_completed_by.as_deref() else {
        return outcome;
    };
    let Some(JsValue::Object(effects)) = outcome.get_mut("effects") else {
        return outcome;
    };
    if effects
        .get("stopCondition")
        .is_none_or(JsValue::is_undefined)
    {
        return outcome;
    }
    effects.shift_remove("stopCondition");
    if by == "teammate-turn" {
        return outcome;
    }
    outcome.shift_remove("stopReason");
    outcome.insert("continue".to_owned(), JsValue::Bool(true));
    outcome
}

/// What the interrupt, the prompt and the Stop cap leave of an outcome (hooks.md, "Hook lifecycle").
fn finished(
    outcome: JsObject,
    request: &DispatchRequest,
    config: &DispatchConfig,
    capped: bool,
) -> JsObject {
    let outcome = with_task_trigger(with_terminal(outcome, &request.session), request);
    let outcome = with_resolved_watch_paths(outcome, &request.session_string("cwd"));
    let quoted = with_original_prompt(outcome, &request.facts);
    let interrupted = with_interrupt(JsValue::Object(quoted), request.signal.is_aborted());
    let interrupted = interrupted.as_object().cloned().unwrap_or_default();
    config.capped(interrupted, request, capped)
}

/// The selected entries under their serials, with how a Monitor call reached each.
fn selected_of(
    entries: &[(u32, JsValue)],
    selection: &super::select::select::Selection,
) -> Vec<(u32, JsValue)> {
    selection
        .selected
        .iter()
        .filter_map(|index| entries.get(*index).cloned())
        .collect()
}

/// The events no hook runs on when the occurrence is Code Mode's code output: from 2.1.328
/// `UserPromptSubmit` hooks "don't receive code output, even when an administrator sets them in
/// managed settings" (code-mode.md, "Move a check from a `UserPromptSubmit` hook"; Agent Plugins
/// Extended §7.6.11.3 item 4, §7.5.8).
const SKIPS_CODE_OUTPUT: [&str; 1] = ["UserPromptSubmit"];

/// The events on which the built-in `web-fetch` agent runs only managed hooks (§7.5.18, §7.5.19).
const WEB_FETCH_MANAGED_ONLY: [&str; 2] = ["SubagentStart", "SubagentStop"];

/// Whether only the hooks of managed settings run on this occurrence.
fn managed_only(request: &DispatchRequest) -> bool {
    request.failed_call == Some(true)
        || (request.web_fetch_agent == Some(true)
            && WEB_FETCH_MANAGED_ONLY.contains(&request.event.as_str()))
}

/// J7.215: on a failed call `PostToolUse` runs only the hooks of managed settings; code output runs
/// no `UserPromptSubmit` hook at all. For the built-in `web-fetch` agent `SubagentStart` and
/// `SubagentStop` run only the hooks of managed settings (§7.6.3 item 8).
fn for_call(selected: Vec<(u32, JsValue)>, request: &DispatchRequest) -> Vec<(u32, JsValue)> {
    if request.from_code == Some(true) && SKIPS_CODE_OUTPUT.contains(&request.event.as_str()) {
        return Vec::new();
    }
    if !managed_only(request) {
        return selected;
    }
    selected
        .into_iter()
        .filter(|(_, each)| {
            each.get("source").and_then(|source| source.get("managed"))
                == Some(&JsValue::Bool(true))
        })
        .collect()
}

/// One dispatch's outcome: the members the host reads (`HookOutcome`), and the deliveries of its
/// background hooks (`background`), each a future the host drives at once: its process runs in it.
pub struct DispatchOutcome {
    /// The outcome, every member but `background`.
    pub outcome: JsObject,
    /// What each background hook hands over once its process ends, in the order they ran.
    pub background: Vec<Delivery>,
}

impl std::fmt::Debug for DispatchOutcome {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DispatchOutcome")
            .field("outcome", &self.outcome)
            .field("background", &self.background.len())
            .finish()
    }
}

impl DispatchOutcome {
    /// An outcome with no background delivery.
    #[must_use]
    pub fn of(mut outcome: JsObject) -> Self {
        outcome.shift_remove("background");
        Self {
            outcome,
            background: Vec::new(),
        }
    }
}

/// One dispatch over `entries`, each under its serial; `capped` is whether the Stop cap counts it
/// (a session counts a `Stop` its core handlers share itself, Agent Plugins Extended §18.1.2, J18.9).
///
/// # Errors
///
/// The facts are not an input the event's schema reads (`buildHookInput` throws).
pub async fn dispatch_event(
    entries: Vec<(u32, JsValue)>,
    request: DispatchRequest,
    config: &DispatchConfig,
    claims: &Arc<dyn Claims>,
    capped: bool,
) -> Result<DispatchOutcome, String> {
    let event = request.event.clone();
    let session = HookSession::deserialize(request.session.clone()).unwrap_or_default();
    // "The count of consecutive continuations resets each time Claude calls a tool": hook or no hook.
    if is_tool_call(&event) && capped {
        config.reset_cap(&request);
    }
    // "until the next CwdChanged event, when Claude Code clears them": whether or not a hook is there.
    config.before_event(&event, &request.signal).await;
    let values: Vec<JsValue> = entries.iter().map(|(_, entry)| entry.clone()).collect();
    let selection = select_handlers(
        &values,
        &SelectRequest {
            event: event.clone(),
            facts: request.facts.clone(),
            session: session.clone(),
            if_evaluator: config.if_evaluator.as_deref(),
            model_catalog: config.model_catalog.as_deref(),
        },
    )
    .await?;
    let facts = request.facts.as_object().cloned().unwrap_or_default();
    let built = build_hook_input(&event, &facts, &session)?;
    let mut issues: Vec<JsValue> = to_js_value(&selection.issues)
        .ok()
        .and_then(|issues| issues.as_array().cloned())
        .unwrap_or_default();
    issues.extend(
        to_js_value(&built.issues)
            .ok()
            .and_then(|issues| issues.as_array().cloned())
            .unwrap_or_default(),
    );
    // A `once` handler another dispatch runs, or a run spent, is left out (`OnceClaims`).
    let eligible = for_call(selected_of(&entries, &selection), &request);
    let taken = if built.input.is_undefined() {
        Vec::new()
    } else {
        claims.take(eligible)
    };
    if taken.is_empty() {
        let idle = idle_outcome(&event, issues);
        return Ok(DispatchOutcome::of(config.capped(idle, &request, capped)));
    }
    let monitor_of = |serial: u32| {
        selection.monitor.iter().find_map(|(index, treatment)| {
            (entries.get(*index).map(|(at, _)| *at) == Some(serial)).then_some(*treatment)
        })
    };
    let selected = taken
        .into_iter()
        .map(|(serial, entry)| Selected {
            serial,
            entry,
            monitor: monitor_of(serial),
        })
        .collect();
    let plan = interrupt_plan(
        &event,
        request.interrupt.as_ref(),
        &*config.run_ports.environment,
    );
    let planned = Planned {
        selected,
        plan,
        input: built.input,
    };
    let (verdicts, background): (Vec<JsObject>, Vec<Option<Delivery>>) =
        run_all(&request, config, planned, claims)
            .await
            .into_iter()
            .map(|Verdict { verdict, delivery }| (verdict, delivery))
            .unzip();
    report(config, &event, &verdicts);
    let outputs = verdicts.iter().map(tagged).collect();
    let limited = config.limit(&event, outputs, &request.signal).await;
    let merged = with_cowork_answers(
        config.merge(&event, limited.outputs, &request.facts),
        request.cowork_cloud,
        &request.facts,
    );
    issues.extend(limited.issues);
    let outcome = assemble(&event, &verdicts, &merged, issues);
    Ok(DispatchOutcome {
        background: background.into_iter().flatten().collect(),
        ..DispatchOutcome::of(finished(outcome, &request, config, capped))
    })
}
