//! Ported from `src/host/session-monitors.ts` at sha256:82d7de8941d1, held to its vectors.
//!
//! The monitors of a session (docs/API.md, "Monitors of a session"): the skills that ran and the
//! monitors started, kept in the session core as the monitor ledger, which a subagent's session
//! shares with its chat session as one `Arc`, found by the parent session's core. Each monitor
//! due is resolved against the session's ports (`session_components::monitors`).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::session_core::SessionCore;
use super::state::{ActivePlugin, HostState};
use crate::js::JsValue;
use crate::js::value::to_js_value;
use crate::loading::resolve::monitor_trigger::{
    InvokedSkill, MonitorEvent, MonitorMode, MonitorStopEvent, monitors_to_start, monitors_to_stop,
    skill_trigger_names,
};

/// A monitor a session started: its plugin's id and its name, unique within the plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorId {
    /// The plugin's full id.
    pub plugin_id: String,
    /// The monitor's name.
    pub name: String,
}

/// The ledger's key of a monitor.
pub fn monitor_key(id: &MonitorId) -> String {
    format!("{}\u{0}{}", id.plugin_id, id.name)
}

/// What decides a session's monitors: the skills that ran, and the monitors it started, by key.
#[derive(Clone, Debug, Default)]
pub struct MonitorLedger {
    /// The skills a successful `expandSkill` ran.
    pub invoked: Vec<InvokedSkill>,
    /// The monitors handed out and not stopped.
    pub started: IndexMap<String, MonitorId>,
}

/// One skill that ran, as plain data.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvokedRecord {
    /// Its plugin's id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_id: Option<String>,
    /// Its names.
    pub names: Vec<String>,
}

/// A session's `MonitorLedger` as plain data (`session.monitorLedger()`): a session opened with it
/// (`SessionOptions.monitorLedger`) continues from it, so reopening a chat's session neither starts a
/// monitor again nor forgets a skill that ran. Judgment (spec/judgments.md).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorLedgerState {
    /// The skills that ran.
    #[serde(default)]
    pub invoked: Vec<InvokedSkill>,
    /// The monitors started.
    #[serde(default)]
    pub started: Vec<MonitorId>,
}

/// `MonitorLedgerState` as the host reads it.
#[derive(Clone, Debug, Serialize)]
pub struct LedgerOut {
    invoked: Vec<InvokedRecord>,
    started: Vec<MonitorId>,
}

/// The live ledger a session starts from: its chat session's own when it is a subagent's (`parent`,
/// the core of `SessionOptions.parentSession`), else its own, empty or continuing `saved`
/// (`SessionOptions.monitorLedger`).
#[must_use]
pub fn monitor_ledger_for(
    parent: Option<&SessionCore>,
    saved: Option<MonitorLedgerState>,
) -> Arc<Mutex<MonitorLedger>> {
    if let Some(parent) = parent {
        return Arc::clone(&parent.monitors);
    }
    let saved = saved.unwrap_or_default();
    Arc::new(Mutex::new(MonitorLedger {
        invoked: saved.invoked,
        started: saved
            .started
            .into_iter()
            .map(|id| (monitor_key(&id), id))
            .collect(),
    }))
}

/// The skill a successful `expandSkill` ran (its plugin and names), for the `on-skill-invoke` monitors.
pub fn record_invocation(core: &SessionCore, plugin_id: Option<String>, names: Vec<String>) {
    core.monitor_ledger()
        .invoked
        .push(InvokedSkill { plugin_id, names });
}

/// The events of this session for one plugin: it started, and each of its skills that ran.
fn events_of(ledger: &MonitorLedger, plugin: &ActivePlugin) -> Vec<MonitorEvent> {
    std::iter::once(MonitorEvent::SessionStart)
        .chain(ledger.invoked.iter().flat_map(|skill| {
            skill_trigger_names(plugin.id(), skill)
                .into_iter()
                .map(|skill| MonitorEvent::SkillInvoked { skill })
        }))
        .collect()
}

/// The plugin's monitors to start now; each is marked started before it resolves.
fn due_of(ledger: &mut MonitorLedger, plugin: &ActivePlugin, mode: &MonitorMode) -> Vec<JsValue> {
    let names: HashSet<String> = ledger
        .started
        .values()
        .filter(|id| id.plugin_id == plugin.id())
        .map(|id| id.name.clone())
        .collect();
    let monitors: Vec<JsValue> = match plugin.entry.plugin.plugin.get("monitors") {
        Some(JsValue::Array(monitors)) => monitors.clone(),
        _ => Vec::new(),
    };
    let mut due: IndexMap<String, JsValue> = IndexMap::new();
    for event in events_of(ledger, plugin) {
        for monitor in monitors_to_start(monitors.clone(), &event, &names, mode) {
            let name = monitor
                .get("name")
                .and_then(JsValue::as_str)
                .unwrap_or_default();
            due.insert(name.to_owned(), monitor);
        }
    }
    for name in due.keys() {
        let id = MonitorId {
            plugin_id: plugin.id().to_owned(),
            name: name.clone(),
        };
        ledger.started.insert(monitor_key(&id), id);
    }
    due.into_values().collect()
}

/// One monitor due, with the plugin whose scope resolves it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Due {
    plugin_id: String,
    monitor: JsValue,
}

/// The monitors of the plugins that run to start now (`MonitorPart.monitorsToStart` before each is
/// resolved), each marked started.
pub fn due_monitors(core: &SessionCore, state: &HostState, mode: &MonitorMode) -> Vec<Due> {
    let mut ledger = core.monitor_ledger();
    state
        .active
        .iter()
        .flat_map(|plugin| {
            due_of(&mut ledger, plugin, mode)
                .into_iter()
                .map(|monitor| Due {
                    plugin_id: plugin.id().to_owned(),
                    monitor,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// What this session's monitors are decided from, as a copy in plain data.
pub fn monitor_ledger(core: &SessionCore) -> LedgerOut {
    let ledger = core.monitor_ledger();
    LedgerOut {
        invoked: ledger
            .invoked
            .iter()
            .map(|skill| InvokedRecord {
                plugin_id: skill.plugin_id.clone(),
                names: skill.names.clone(),
            })
            .collect(),
        started: ledger.started.values().cloned().collect(),
    }
}

/// The started monitors to stop now: none for `plugin-disabled` ("Claude Code doesn't stop monitors
/// that are already running"), all of them for `session-ended`, which forgets them.
pub fn stop_monitors(core: &SessionCore, event: MonitorStopEvent) -> Vec<MonitorId> {
    let mut ledger = core.monitor_ledger();
    let started = ledger
        .started
        .values()
        .filter_map(|id| to_js_value(id).ok())
        .collect();
    let stopping: Vec<MonitorId> = monitors_to_stop(started, event)
        .into_iter()
        .filter_map(|id| MonitorId::deserialize(id).ok())
        .collect();
    for id in &stopping {
        ledger.started.shift_remove(&monitor_key(id));
    }
    stopping
}
