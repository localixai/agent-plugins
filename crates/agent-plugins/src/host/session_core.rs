//! Ported from `src/host/session-core.ts` at sha256:b9ac0f613c3c, held to its vectors.
//!
//! The state of a session that must outlive a turn, made once by `openSession` and shared by every
//! view `withTurn` makes: the hooks registered so far, with the skills' (a `once` hook that ran is
//! gone for every later turn), what each prefix of `addHooks` registered, the dynamic watch list,
//! the background deliveries and the repeats of an async `SessionStart`. The crate tells its parts
//! apart by numbers it hands out, never by the identity of a host object: each registered handler has a serial, each
//! registration a serial, and the state is the facts the host hands over when it takes one up.
//!
//! The skill-hook ledger (`session_skill_hooks`) and the monitor ledger (`session_monitors`, shared
//! with a subagent's session as one `Arc`) are the core's too.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::session_monitors::{MonitorLedger, MonitorLedgerState, monitor_ledger_for};
use super::session_registry::initial_registry;
use super::session_skill_hooks::{SkillHookLedger, settle_ledger};
use super::session_start_repeats::SessionStartRepeats;
use crate::hooks::contracts::RegisteredHandler as HandlerFacts;
use crate::hooks::register::HookGroup;
use crate::hooks::select::once::{Claims, OnceClaims};
use crate::js::JsValue;

/// A hooks file in the shape of the `hooks` key of settings.
pub type HooksSettings = IndexMap<String, Vec<HookGroup>>;

/// One plugin that runs, as the registry reads it: its full id, its manifest name and its hooks.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveHooks {
    /// The `name@marketplace` id.
    pub id: String,
    /// The manifest name.
    pub name: String,
    /// Its hooks file.
    #[serde(default)]
    pub hooks: HooksSettings,
}

/// The `hooks` of one settings file.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ScopedHooks {
    /// The scope of the file (`PolicyScope`).
    pub scope: String,
    /// Its hooks.
    #[serde(default)]
    pub hooks: HooksSettings,
}

/// The part of the hook gates the registry reads (`HookSessionGates`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenGates {
    /// The `hooks` of each settings file that declares any, highest precedence first.
    #[serde(default)]
    pub settings_hooks: Vec<ScopedHooks>,
    /// `strictPluginOnlyCustomization` locks the `hooks` surface.
    #[serde(default)]
    pub plugin_only_hooks: bool,
}

/// The state a session last took up, as the facts the registry reads (`Seen`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    /// The plugins that run, in the order given.
    #[serde(default)]
    pub active: Vec<ActiveHooks>,
    /// The gates its settings give.
    #[serde(default)]
    pub gates: SeenGates,
}

/// A handler the registry holds, under the serial it was registered with.
#[derive(Clone, Debug)]
pub struct Held {
    /// Its identity: a hook registered again under the same id is a new serial.
    pub serial: u32,
    /// `RegisteredHandler.id`.
    pub id: String,
    /// The `RegisteredHandler`, as the host reads it.
    pub entry: JsValue,
    /// Its source and plugin, as the rules read them.
    pub facts: HandlerFacts,
}

/// What one prefix registered: the ids to remove, under the serial of that registration.
#[derive(Clone, Debug)]
pub struct Registration {
    /// Which registration of the prefix this is (`===` in the TypeScript).
    pub serial: u32,
    /// The ids it registered.
    pub ids: Vec<String>,
}

/// The mutable part of a session's core.
#[derive(Debug, Default)]
pub struct CoreState {
    /// The state and gates the registry was last made for.
    pub(crate) seen: Seen,
    /// The registered handlers, in registry order.
    pub(crate) registry: Vec<Held>,
    /// Their entries, as the selection rules read them.
    pub(crate) values: Vec<JsValue>,
    /// What each prefix registered through `addHooks` or a skill, by prefix.
    pub(crate) registrations: IndexMap<String, Registration>,
    /// The dynamic part of the FileChanged watch list: the last `watchPaths` an output returned.
    pub(crate) watch_paths: Vec<String>,
    pub(crate) next_serial: u32,
    pub(crate) revision: u32,
    pub(crate) answered: Option<u32>,
    pub(crate) sent: BTreeSet<u32>,
}

impl CoreState {
    /// The next serial, never given before in this session.
    pub const fn serial(&mut self) -> u32 {
        let serial = self.next_serial;
        self.next_serial = self.next_serial.wrapping_add(1);
        serial
    }

    /// `entries` as held handlers, each under a new serial; an entry that is not a handler is left
    /// out (none is: they come from `registerHooks`).
    pub fn hold(&mut self, entries: Vec<JsValue>) -> Vec<Held> {
        entries
            .into_iter()
            .filter_map(|entry| {
                let facts = HandlerFacts::deserialize(entry.clone()).ok()?;
                let id = entry.get("id").and_then(JsValue::as_str)?.to_owned();
                Some(Held {
                    serial: self.serial(),
                    id,
                    entry,
                    facts,
                })
            })
            .collect()
    }

    /// Replaces the registry; the mirror of the host's reads it again.
    pub fn set_registry(&mut self, registry: Vec<Held>) {
        self.values = registry.iter().map(|held| held.entry.clone()).collect();
        self.registry = registry;
        self.revision = self.revision.wrapping_add(1);
    }

    /// The registry's entries, as the host reads them.
    pub fn entry_values(&self) -> &[JsValue] {
        &self.values
    }
}

/// The core of one session.
#[derive(Debug, Default)]
pub struct SessionCore {
    pub(crate) state: Mutex<CoreState>,
    /// What each async `SessionStart` hook last gave, so a repeat is not handed on again.
    pub(crate) session_starts: SessionStartRepeats,
    /// The `once` handlers its dispatches hold and spent, by serial.
    pub(crate) once: OnceClaims,
    /// What the skills' hooks used of their limits.
    pub(crate) skill_hooks: Mutex<SkillHookLedger>,
    /// The skills that ran and the monitors started, shared with a subagent's session.
    pub(crate) monitors: Arc<Mutex<MonitorLedger>>,
    /// The path-scoped skills a touched file activated, for the session's life (`session_skills`).
    pub(crate) activated: Mutex<Vec<String>>,
}

/// A session's dispatches claim its `once` handlers by serial, and a run that spends one drops it
/// from the registry at once (a background one when its process ends): the hook is gone for every
/// later turn, and one registered again under the same id while the run was in flight stays.
impl Claims for SessionCore {
    fn take(&self, selected: Vec<(u32, JsValue)>) -> Vec<(u32, JsValue)> {
        self.once.take(selected)
    }

    fn settle(&self, serial: u32, entry: &JsValue, succeeded: bool) {
        if self.once.settle(serial, entry, succeeded) {
            super::session_registry::drop_spent(&mut self.lock(), &[serial]);
        }
    }
}

impl SessionCore {
    /// Its state, for one operation.
    pub fn lock(&self) -> MutexGuard<'_, CoreState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Its skill-hook ledger, for one operation.
    pub fn skill_hooks(&self) -> MutexGuard<'_, SkillHookLedger> {
        self.skill_hooks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Its monitor ledger, for one operation.
    pub fn monitor_ledger(&self) -> MutexGuard<'_, MonitorLedger> {
        self.monitors.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The registry as the host's mirror reads it: the serials in registry order, and the entries of
/// those it was not sent before (an entry never changes under its serial).
#[derive(Debug, Serialize)]
pub struct Mirror {
    serials: Vec<u32>,
    fresh: Vec<(u32, JsValue)>,
}

impl SessionCore {
    /// The core of a session opened over `seen`: the registry its state declares, and the monitor
    /// ledger of `parent` (a subagent's session) or its own, continuing `saved` (`createSessionCore`).
    #[must_use]
    pub fn create(seen: Seen, parent: Option<&Self>, saved: Option<MonitorLedgerState>) -> Self {
        let core = Self {
            monitors: monitor_ledger_for(parent, saved),
            ..Self::default()
        };
        {
            let mut state = core.lock();
            let declared = initial_registry(&seen);
            let registry = state.hold(declared);
            state.set_registry(registry);
            state.seen = seen;
        }
        core
    }

    /// The registry since the host last read it; `None` when it has not changed.
    pub fn entries(&self) -> Option<Mirror> {
        let mut state = self.lock();
        if state.answered == Some(state.revision) {
            return None;
        }
        state.answered = Some(state.revision);
        let serials: Vec<u32> = state.registry.iter().map(|held| held.serial).collect();
        let fresh = state
            .registry
            .iter()
            .filter(|held| !state.sent.contains(&held.serial))
            .map(|held| (held.serial, held.entry.clone()))
            .collect();
        state.sent = serials.iter().copied().collect();
        Some(Mirror { serials, fresh })
    }

    /// Brings a session over to a new state (docs/API.md, "Updating"): the handlers of kind `plugin` and
    /// `settings` are rebuilt from it; those a session registered since it opened (skill, agent,
    /// session) stay unless their plugin no longer runs or the new plugin-only lock silences them; the
    /// registrations and the skill-hook ledger follow what stayed. A consumed `once` key stays consumed
    /// (its handler is not in the registry to come back), and the dynamic watch list is kept. The host
    /// calls it once per state object it has not taken up (`currentOf`).
    pub fn take_up(&self, seen: Seen) {
        let mut state = self.lock();
        super::session_registry::refresh_registry(&mut state, &seen);
        settle_ledger(&mut self.skill_hooks(), &seen);
        state.seen = seen;
    }
}

/// The core shared with what outlives a call (a registration's `remove`).
pub type SharedCore = Arc<SessionCore>;

crate::registry::exports! {
    "host/session-core" {
        "monitorKey" => ok |id: super::session_monitors::MonitorId| super::session_monitors::monitor_key(&id);
    }
}
