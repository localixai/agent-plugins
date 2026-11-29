//! Ported from `src/host/session-core-dispatch.ts` at sha256:1b197e2af78c, held to its vectors.
//!
//! One occurrence for both forms (Agent Plugins Extended §18.1.2, "When each side runs"): with no
//! core handler on it the dispatch is Claude Code's alone, exactly as without core packages
//! (principle 1). `PreToolUse` runs Claude Code's handlers first and the core's on the input the call
//! would now run with, a denial included (J18.1); every other shared event runs both sides together
//! and waits for both (J18.2). On `Stop` the cap counts the combined continuation once (J18.9).
//!
//! The Claude Code side is the caller's function (`claude(capped)`, the session's own dispatch over
//! its engine, `session_engine`); the core side, the combination and the cap are the core's.

use serde::Deserialize;

use super::session_core_hooks::{CoreHandlerUse, run_core_side, selected_core_handlers};
use crate::format::core::hooks::CoreHookEvent;
use crate::hooks::core::combine::combine_core;
use crate::hooks::core::input::{OccurrenceContext, core_occurrence, needs_turn_origin};
use crate::hooks::core::types::{CoreCallFacts, CoreOccurrence};
use crate::hooks::dispatch::DispatchOutcome;
use crate::hooks::verdict::stop_block_cap::{CapWhere, StopBlockCap};
use crate::js::{JsObject, JsValue, promise_all_pair};
use crate::ports::{BoxFuture, Signal};

/// Where the occurrence happens.
#[derive(Debug, Deserialize)]
pub struct DispatchContext {
    /// The working directory.
    pub cwd: String,
    /// The hooks fire in a subagent.
    pub subagent: bool,
}

/// One dispatch of a session, both forms (`CoreDispatch`).
pub struct CoreDispatch<'a> {
    /// The event.
    pub event: String,
    /// Its facts.
    pub facts: JsValue,
    /// What the core side reads.
    pub use_: CoreHandlerUse<'a>,
    /// Where it happens.
    pub context: DispatchContext,
    /// What the host knows of the call.
    pub core: Option<CoreCallFacts>,
    /// A limit to some sources of hooks.
    pub sources_only: Option<Vec<String>>,
    /// The session's Stop cap.
    pub stop_cap: &'a StopBlockCap,
    /// Aborts the dispatch.
    pub signal: Signal,
}

/// The Claude Code side: the session's own dispatch, `capped` when the Stop cap counts it.
pub type ClaudeSide<'a> =
    &'a (dyn Fn(bool) -> BoxFuture<'a, Result<DispatchOutcome, String>> + Send + Sync);

/// The decisions under which no `updatedInput` applies (§7.5.11; the core's `hooks/output/merge_gates.rs`).
const KEEPS_INPUT: [Option<&str>; 3] = [None, Some("allow"), Some("ask")];

/// The input the call would run with after Claude Code's handlers (J18.1).
fn effective_facts(outcome: &JsObject, facts: &JsValue) -> JsValue {
    let effects = outcome.get("effects");
    let member = |name: &str| {
        effects
            .and_then(|it| it.get(name))
            .filter(|it| !it.is_undefined())
    };
    let decision = member("permissionDecision").and_then(JsValue::as_str);
    let blocked = outcome
        .get("block")
        .is_some_and(|block| !block.is_undefined());
    let applies = !blocked && KEEPS_INPUT.contains(&decision);
    match (member("updatedInput"), facts) {
        (Some(updated), JsValue::Object(members)) if applies => {
            let mut members = members.clone();
            members.insert("tool_input".to_owned(), updated.clone());
            JsValue::Object(members)
        }
        _ => facts.clone(),
    }
}

fn occurrence_of(request: &CoreDispatch<'_>, facts: &JsValue) -> Option<CoreOccurrence> {
    let context = OccurrenceContext {
        session_id: request.use_.session.session_id.clone(),
        cwd: request.context.cwd.clone(),
        subagent: request.context.subagent,
        facts: request.core.clone().unwrap_or_default(),
    };
    core_occurrence(&request.event, facts, &context)
}

/// J18.7: a `system` turn holds peer and channel messages, which fire core `UserPromptSubmit`, and
/// task notifications and automatic continuations, which do not. Only the host knows which, so with
/// a core handler to run the dispatch refuses one without `turnOrigin` rather than guess.
fn require_turn_origin(request: &CoreDispatch<'_>) -> Result<(), String> {
    let core = request.core.clone().unwrap_or_default();
    if !needs_turn_origin(&request.event, &request.facts, &core) {
        return Ok(());
    }
    if selected_core_handlers(&request.use_, CoreHookEvent::UserPromptSubmit).is_empty() {
        return Ok(());
    }
    Err("dispatch UserPromptSubmit: a turn whose source is \"system\" needs SessionDispatchOptions.core.turnOrigin (\"external\" or \"client\") when a core package handles UserPromptSubmit (Agent Plugins Extended §18.1.2, J18.7)".to_owned())
}

/// Whether core handlers take part: a dispatch limited to sources without plugins has none.
fn first_occurrence(request: &CoreDispatch<'_>) -> Result<Option<CoreOccurrence>, String> {
    if let Some(only) = &request.sources_only
        && !only.iter().any(|kind| kind == "plugin")
    {
        return Ok(None);
    }
    require_turn_origin(request)?;
    let Some(occurrence) = occurrence_of(request, &request.facts) else {
        return Ok(None);
    };
    let none = selected_core_handlers(&request.use_, occurrence.event).is_empty();
    Ok((!none).then_some(occurrence))
}

/// The dispatch of both forms; `claude(capped)` runs the Claude Code side.
///
/// # Errors
///
/// A `system` turn without `turnOrigin` when a core package handles `UserPromptSubmit` (J18.7),
/// what the Claude Code side rejects with, or a core handler's runner that failed.
pub async fn dispatch_both_forms(
    request: CoreDispatch<'_>,
    claude: ClaudeSide<'_>,
) -> Result<DispatchOutcome, String> {
    let Some(first) = first_occurrence(&request)? else {
        return claude(true).await;
    };
    let CoreDispatch {
        facts,
        signal,
        use_,
        ..
    } = &request;
    if first.event == CoreHookEvent::PreToolUse {
        let claude_side = claude(true).await?;
        let occurrence =
            occurrence_of(&request, &effective_facts(&claude_side.outcome, facts)).unwrap_or(first);
        return Ok(DispatchOutcome {
            outcome: combine_core(
                &claude_side.outcome,
                &run_core_side(use_, occurrence, signal)
                    .await
                    .map_err(|failure| failure.message)?,
                facts,
            ),
            ..claude_side
        });
    }
    let stop = first.event == CoreHookEvent::Stop;
    let claude_side = claude(!stop);
    let core_side = Box::pin(run_core_side(use_, first, signal));
    let (outcome, side) = promise_all_pair(claude_side, core_side).await;
    let outcome = outcome?;
    let side = side.map_err(|failure| failure.message)?;
    let combined = combine_core(&outcome.outcome, &side, facts);
    if !stop {
        return Ok(DispatchOutcome {
            outcome: combined,
            ..outcome
        });
    }
    let at = CapWhere {
        session_id: use_.session.session_id.clone(),
        facts: facts.clone(),
    };
    Ok(DispatchOutcome {
        outcome: request
            .stop_cap
            .apply(combined, &at, request.use_.ports.environment),
        ..outcome
    })
}
