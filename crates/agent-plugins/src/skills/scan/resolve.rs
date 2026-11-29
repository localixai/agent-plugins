//! Ported from `src/skills/scan/resolve.ts` at sha256:0c4aafdfe25a, held to its vectors.
//!
//! Which skill a name runs when several share it (skills.md, "Resolve skills that share a name",
//! "How a skill gets its command name", "Run a same-named skill from an added directory", "When a
//! synced skill name matches another command"). The scans of every scope go in, the skills and
//! commands a session lists come out, each with the names that invoke it.
//!
//! Every scope has a naming strategy in one registry typed over the scopes: the names it prefers,
//! the names it falls back to when none of those is free, and whether names are compared as the
//! synced skills' are (ignoring case, spacing and invisible characters).

use std::collections::{HashMap, HashSet};

use indexmap::IndexSet;
use serde::{Deserialize, Serialize};

use super::locations::{ScanScope, scope_rule};
use super::names::relative_below;
use super::scan_types::ScannedEntry;
use crate::format::skill_types::BodyReader;
use crate::js::Set;
use crate::js::{JsObject, JsValue};

mod claims;
use claims::{Claims, Placed, place, prefixes_of};

/// Who holds a name: a skill or command file of the folders, or (absent) another source of
/// commands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameHolder {
    /// The scope it was read from.
    pub scope: ScanScope,
    /// Its file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// A name an entry would have liked and did not get, and who has it (skills.md, "When a synced
/// skill name matches another command").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YieldedName {
    /// The name.
    pub name: String,
    /// The folder skill or command file that uses it; absent for a built-in command, a plugin
    /// skill or an MCP prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_by: Option<NameHolder>,
}

/// One listed skill or command of the folders.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedFolderSkill {
    /// The skill or command, without its body, with its listed command (`/apps/web:deploy`,
    /// `/cli:verify`).
    pub invocable: JsObject,
    /// Reads its body when it runs (`ScannedEntry.readBody`).
    #[serde(skip)]
    pub read_body: BodyReader,
    /// The scope it was read from.
    pub scope: ScanScope,
    /// Every name that invokes it, the listed command first.
    pub names: Vec<String>,
    /// The names it prefers that another command already used: a synced skill that lost its short
    /// name lists it here.
    pub yielded: Vec<YieldedName>,
}

/// An entry that lost its name to another, for a host that wants to say so.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShadowedEntry {
    /// The scope it was read from.
    pub scope: ScanScope,
    /// The command it would have had.
    pub command: String,
    /// Its file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// What the resolution lists and what it leaves out.
#[derive(Clone, Debug, Serialize)]
pub struct Resolution {
    /// The listed skills and commands.
    pub resolved: Vec<ResolvedFolderSkill>,
    /// The entries that lost every name.
    pub shadowed: Vec<ShadowedEntry>,
}

/// The commands other sources already use, as the host gives them (`Iterable<string>`).
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Taken {
    /// An array.
    List(Vec<String>),
    /// A `Set`.
    Set(Set<String>),
}

/// What `resolveFolderSkills` resolves against.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveFolderOptions {
    /// The working directory the nested skills' qualified names are relative to.
    pub cwd: String,
    /// The added directories, in order: their folder names prefix a clashing skill.
    #[serde(default)]
    pub added_directories: Option<Vec<String>>,
    /// Commands other sources already use: built-in commands, bundled skills, plugin skills, MCP
    /// prompts. Only a synced skill's short name yields to them.
    #[serde(default)]
    pub taken: Option<Taken>,
}

struct Naming {
    preferred: Vec<String>,
    fallback: Vec<String>,
    /// Compare as synced skills do: case, spacing, invisible characters and compatibility forms
    /// ignored.
    folded: bool,
}

struct NamingContext<'a> {
    options: &'a ResolveFolderOptions,
    prefixes: HashMap<String, String>,
}

fn is_skill(invocable: &JsObject) -> bool {
    invocable.contains_key("dir")
}

fn text_of<'a>(invocable: &'a JsObject, key: &str) -> Option<&'a str> {
    invocable.get(key).and_then(JsValue::as_str)
}

fn unique(names: Vec<String>) -> Vec<String> {
    names
        .into_iter()
        .collect::<IndexSet<_>>()
        .into_iter()
        .collect()
}

/// `deploy` by its frontmatter `name` or by its folder: both invoke a skill in a folder scope.
fn own_names(entry: &ScannedEntry) -> Naming {
    let command = text_of(&entry.invocable, "command")
        .unwrap_or_default()
        .to_owned();
    Naming {
        preferred: unique(vec![command, entry.dir_name.clone()]),
        fallback: Vec::new(),
        folded: false,
    }
}

/// `NAMING[entry.scope](entry, context)`.
fn naming_of(entry: &ScannedEntry, context: &NamingContext<'_>) -> Naming {
    match entry.scope {
        ScanScope::Managed | ScanScope::User | ScanScope::Project => own_names(entry),
        ScanScope::Nested => Naming {
            fallback: vec![format!(
                "{}:{}",
                relative_below(&context.options.cwd, &entry.base),
                entry.dir_name
            )],
            ..own_names(entry)
        },
        ScanScope::Additional => Naming {
            // Only a skill gets the prefix: a command of an added directory "runs your project's
            // command" instead (permissions.md, "Additional directories grant file access, not
            // configuration").
            fallback: if is_skill(&entry.invocable) {
                let prefix = context.prefixes.get(&entry.base).unwrap_or(&entry.base);
                vec![format!("{prefix}:{}", entry.dir_name)]
            } else {
                Vec::new()
            },
            ..own_names(entry)
        },
        ScanScope::Synced => {
            let command = text_of(&entry.invocable, "command").unwrap_or_default();
            let short = if is_skill(&entry.invocable) {
                text_of(&entry.invocable, "name").unwrap_or_default()
            } else {
                command
            };
            Naming {
                preferred: vec![short.to_owned(), command.to_owned()],
                fallback: Vec::new(),
                folded: true,
            }
        }
    }
}

/// Skills of the folder scopes first, then command files (a skill wins over a command), then
/// synced skills.
fn in_phases(entries: Vec<&ScannedEntry>) -> Vec<&ScannedEntry> {
    let mut ranked = entries;
    ranked.sort_by_key(|entry| scope_rule(entry.scope).rank);
    let synced = |entry: &&ScannedEntry| entry.scope == ScanScope::Synced;
    let local: Vec<&ScannedEntry> = ranked
        .iter()
        .copied()
        .filter(|entry| !synced(entry))
        .collect();
    let skills = local
        .iter()
        .copied()
        .filter(|entry| is_skill(&entry.invocable));
    let commands = local
        .iter()
        .copied()
        .filter(|entry| !is_skill(&entry.invocable));
    skills
        .chain(commands)
        .chain(ranked.iter().copied().filter(synced))
        .collect()
}

/// One entry per real target: the same folder reached through several links loads once.
fn once_per_target(entries: &[ScannedEntry]) -> Vec<&ScannedEntry> {
    let mut seen = HashSet::new();
    entries
        .iter()
        .filter(|entry| {
            let Some(canonical) = &entry.canonical else {
                return true;
            };
            let kind = if is_skill(&entry.invocable) {
                "skill"
            } else {
                "command"
            };
            seen.insert(format!("{kind}:{canonical}"))
        })
        .collect()
}

/// The listed skills and commands of the folders, each with the names that invoke it.
#[must_use]
pub fn resolve_folder_skills(
    scanned: &[ScannedEntry],
    options: &ResolveFolderOptions,
) -> Resolution {
    let taken = match &options.taken {
        None => &[][..],
        Some(Taken::List(names)) => names.as_slice(),
        Some(Taken::Set(names)) => names.members.as_slice(),
    };
    let mut claims = Claims::new(taken);
    let context = NamingContext {
        options,
        prefixes: prefixes_of(options.added_directories.as_deref().unwrap_or_default()),
    };
    let mut resolution = Resolution {
        resolved: Vec::new(),
        shadowed: Vec::new(),
    };
    for entry in in_phases(once_per_target(scanned)) {
        match place(entry, &mut claims, &context) {
            Placed::Resolved(resolved) => resolution.resolved.push(resolved),
            Placed::Shadowed(shadowed) => resolution.shadowed.push(shadowed),
        }
    }
    resolution
}
