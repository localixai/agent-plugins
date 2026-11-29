//! Ported from `src/host/session-skill-hooks.ts` at sha256:a17bb50c55db, held to its vectors.
//!
//! hooks.md, "Hooks in skills and agents": a skill's hooks are registered when it is invoked and
//! keep running for the rest of the session; "Limits on skill hooks": each source of skills registers
//! at most 1,024 hooks and 16,384 matcher characters per session, and a skill past the limit
//! "registers none of its hooks". Judgment: invoking a skill again replaces its own hooks and counts
//! them once (spec/judgments.md).
//!
//! The ledger of what the skills used is the session core's (`SessionCore.skill_hooks`), keyed by
//! source and by skill prefix, so one call admits, counts and registers a skill's hooks.

use indexmap::IndexMap;

use super::session_core::{Seen, SharedCore};
use super::session_registry::{drop_registration, register_entries};
use crate::format::issues::{PluginIssue, warning};
use crate::hooks::register::{HookDeclaration, HookGroup, register_hooks};
use crate::js::value::to_js_value;
use crate::js::{JsObject, JsValue};
use crate::skills::expand_policy::{SkillOrigin, SkillOriginKind};
use crate::skills::hook_limits::{
    HookUsage, HooksSettings, NO_HOOKS_YET, admit_skill_hooks, hook_source_of,
};

/// What one skill's hooks used: its own counts, and where they count and whose they are.
#[derive(Clone, Debug)]
pub struct CountedHooks {
    /// The source of skills it counts under (`hookSourceOf`).
    pub source: String,
    /// The plugin the skill belongs to; the counts go when the plugin stops running.
    pub plugin_id: Option<String>,
    /// Its own counts.
    pub usage: HookUsage,
}

/// What a skill's hooks have used of the limits of hooks.md, "Limits on skill hooks": per source of
/// skills (`used`), and per skill (`counted`) so that invoking a skill again counts its hooks once.
/// `used` is always the sum of `counted` by source; an update rebuilds it from the survivors.
#[derive(Clone, Debug, Default)]
pub struct SkillHookLedger {
    /// Per source of skills.
    pub used: IndexMap<String, HookUsage>,
    /// Per skill prefix.
    pub counted: IndexMap<String, CountedHooks>,
}

/// The skill whose hooks register: its plugin, origin and command (an `Entry`'s facts).
#[derive(Clone, Debug)]
pub struct SkillOfHooks {
    /// The plugin's id, for a plugin's skill.
    pub plugin_id: Option<String>,
    /// Where the skill came from.
    pub origin: SkillOrigin,
    /// Its command name.
    pub command: String,
}

/// Admits, counts and registers the hooks of `skill` in the session `core`; the warning when its
/// source is past the limit, which registers none of them.
pub fn register_skill_hooks(
    core: &SharedCore,
    skill: &SkillOfHooks,
    hooks: &HooksSettings,
) -> Vec<PluginIssue> {
    let source = hook_source_of(&skill.origin);
    let kind = skill
        .plugin_id
        .clone()
        .unwrap_or_else(|| kind_name(skill.origin.kind));
    let prefix = format!("skill:{kind}:{}", skill.command);
    {
        let mut ledger = core.skill_hooks();
        let others = ledger.used.get(&source).copied().unwrap_or(NO_HOOKS_YET);
        let own = ledger
            .counted
            .get(&prefix)
            .map_or(NO_HOOKS_YET, |counted| counted.usage);
        let base = HookUsage {
            hooks: others.hooks - own.hooks,
            matcher_chars: others.matcher_chars - own.matcher_chars,
        };
        let admission = admit_skill_hooks(base, hooks);
        if !admission.admitted {
            return vec![warning(
                &format!("/{}", skill.command),
                &format!(
                    "Skill \"{}\" registers none of its hooks: {source} is past its limit of 1,024 hooks or 16,384 matcher characters",
                    skill.command
                ),
            )];
        }
        ledger.used.insert(source.clone(), admission.used);
        ledger.counted.insert(
            prefix.clone(),
            CountedHooks {
                source,
                plugin_id: skill.plugin_id.clone(),
                usage: HookUsage {
                    hooks: admission.used.hooks - base.hooks,
                    matcher_chars: admission.used.matcher_chars - base.matcher_chars,
                },
            },
        );
    }
    let declaration = HookDeclaration {
        id_prefix: prefix.clone(),
        source: skill_hook_source(skill.origin.kind),
        plugin_id: skill.plugin_id.clone(),
    };
    let groups: IndexMap<String, Vec<HookGroup>> = hooks
        .iter()
        .map(|(event, groups)| {
            let groups = groups
                .iter()
                .map(|group| HookGroup {
                    matcher: group.matcher.clone(),
                    hooks: group.hooks.clone(),
                })
                .collect();
            (event.clone(), groups)
        })
        .collect();
    let entries = register_hooks(&groups, &declaration)
        .iter()
        .filter_map(|entry| to_js_value(entry).ok())
        .collect();
    // The registration is not kept: a skill's hooks last the session, and invoking the
    // skill again replaces them by prefix.
    register_entries(core, &prefix, entries);
    Vec::new()
}

/// `SkillOriginKind` as its name, the prefix of a skill with no plugin.
fn kind_name(kind: SkillOriginKind) -> String {
    match kind {
        SkillOriginKind::Plugin => "plugin",
        SkillOriginKind::Managed => "managed",
        SkillOriginKind::User => "user",
        SkillOriginKind::Project => "project",
        SkillOriginKind::Synced => "synced",
        SkillOriginKind::Bundled => "bundled",
    }
    .to_owned()
}

/// The trust and lock facts a skill's frontmatter hooks carry, per origin (hooks.md, "Hooks in skills
/// and agents": a project skill's hooks "follow the same workspace trust rule as hooks in settings
/// files"; "Limits on skill hooks": a plugin-only lock keeps those of "a plugin skill, a bundled
/// skill, or a skill in the managed settings directory"). A skill synced from claude.ai counts as
/// the user's own (settings-reference.md, `strictPluginOnlyCustomization`).
fn skill_hook_source(kind: SkillOriginKind) -> JsValue {
    let mut source = JsObject::new();
    source.insert("kind".to_owned(), JsValue::String("skill".to_owned()));
    source.insert("label".to_owned(), JsValue::String("[skill]".to_owned()));
    match kind {
        SkillOriginKind::Plugin | SkillOriginKind::Bundled => {}
        SkillOriginKind::Managed => {
            source.insert("managed".to_owned(), JsValue::Bool(true));
        }
        SkillOriginKind::User | SkillOriginKind::Synced => {
            source.insert("scope".to_owned(), JsValue::String("user".to_owned()));
        }
        SkillOriginKind::Project => {
            source.insert("scope".to_owned(), JsValue::String("project".to_owned()));
        }
    }
    JsValue::Object(source)
}

/// The ledger after an update (`settleLedger` of `session-core.ts`): the counts of skills whose
/// plugin no longer runs go, and `used` is summed again from the counts that stay, so the
/// 1,024-hook limit is what the survivors used. Judgment (spec/judgments.md): a skill whose `once`
/// hook ran still counts, as it was registered.
pub fn settle_ledger(ledger: &mut SkillHookLedger, seen: &Seen) {
    ledger.counted.retain(|_, own| {
        own.plugin_id
            .as_ref()
            .is_none_or(|id| seen.active.iter().any(|plugin| &plugin.id == id))
    });
    ledger.used.clear();
    for own in ledger.counted.values() {
        let before = ledger
            .used
            .get(&own.source)
            .copied()
            .unwrap_or(NO_HOOKS_YET);
        ledger.used.insert(
            own.source.clone(),
            HookUsage {
                hooks: before.hooks + own.usage.hooks,
                matcher_chars: before.matcher_chars + own.usage.matcher_chars,
            },
        );
    }
}

/// Leaving the conversation (Agent Plugins Extended §7.1.4 item 2: exit, `/clear`, `/resume`) removes
/// every skill's hooks, found by the prefixes the ledger recorded (a host's own `addHooks` stays);
/// what they used of the limits on skill hooks goes with them, as it does for a skill whose plugin
/// no longer runs, so the next conversation counts afresh.
pub fn drop_skill_registrations(core: &SharedCore) {
    let mut state = core.lock();
    let mut ledger = core.skill_hooks();
    for prefix in ledger.counted.keys() {
        drop_registration(&mut state, prefix);
    }
    ledger.counted.clear();
    ledger.used.clear();
}
