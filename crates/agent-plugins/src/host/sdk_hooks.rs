//! Ported from `src/host/sdk-hooks.ts` at sha256:ae35f1290e84, held to its vectors.
//!
//! The plugins' hooks of a session as the `hooks` option of a Claude Agent SDK query
//! (agent-sdk/hooks.md, "Configure hooks"): one callback per event, with no matcher, that dispatches
//! the event to the session and answers with the merged outcome. The session selects the handlers
//! (matchers, gates, `once`, `if`) at each call, so hooks a skill or a reload adds later still run.
//!
//! Judgment (spec/judgments.md): the SDK cancels a callback at its matcher's `timeout` ("When
//! omitted, Claude Code applies the event's default timeout"), and the kit runs each handler under
//! its own; the matcher's timeout is the longest a handler of the event had when the hooks were
//! built, so the SDK never cuts a handler before the kit would. An input the event's schema refuses
//! throws, which the SDK reports as a failed callback ("the action goes ahead").
//!
//! The callbacks are the SDK's (closures over the session), so they stay the host's; the crate
//! answers each event's matcher timeout in one call.

use indexmap::IndexMap;

use crate::hooks::handlers::timeouts::{TimedEntry, TimeoutPlan, handler_timeout_ms};

/// The longest limit, in whole seconds, among the handlers of `event`; `None` when none has one.
fn timeout_seconds_of(event: &str, entries: &[TimedEntry]) -> Option<f64> {
    let plan = TimeoutPlan::default();
    entries
        .iter()
        .filter(|entry| entry.event == event)
        .filter_map(|entry| handler_timeout_ms(entry, &plan))
        .reduce(f64::max)
        .map(|longest| (longest / 1000.0).ceil())
}

/// The matcher timeout of each of `events` that has one, in seconds, over the session's `entries`
/// (`session.hookEntries()` when the hooks are built).
#[must_use]
pub fn sdk_timeouts(entries: &[TimedEntry], events: Vec<String>) -> IndexMap<String, f64> {
    events
        .into_iter()
        .filter_map(|event| timeout_seconds_of(&event, entries).map(|timeout| (event, timeout)))
        .collect()
}
