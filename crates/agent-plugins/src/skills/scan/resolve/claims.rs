//! Part of the port of `src/skills/scan/resolve.ts`: the names claimed, the prefixes and where an
//! entry is placed.

use super::{
    NameHolder, NamingContext, ResolvedFolderSkill, ShadowedEntry, YieldedName, is_skill,
    naming_of, text_of,
};
use crate::js::{JsObject, JsValue};
use crate::skills::scan::locations::ScanScope;
use crate::skills::scan::names::{fold_name, relative_below, segments_of};
use crate::skills::scan::scan_types::ScannedEntry;
use std::collections::HashMap;

/// The names in use, exactly and folded. The commands other sources use (`taken`) count for a
/// synced skill's short name only: a skill of the folders replaces a built-in command of its name
/// (skills.md, "Resolve skills that share a name").
pub(super) struct Claims {
    pub(super) exact: HashMap<String, NameHolder>,
    pub(super) folded: HashMap<String, Option<NameHolder>>,
}

impl Claims {
    pub(super) fn new(others: &[String]) -> Self {
        Self {
            exact: HashMap::new(),
            folded: others.iter().map(|name| (fold_name(name), None)).collect(),
        }
    }

    fn add(&mut self, name: &str, holder: &NameHolder) {
        self.exact.insert(name.to_owned(), holder.clone());
        self.folded.insert(fold_name(name), Some(holder.clone()));
    }

    fn free(&self, name: &str, folded: bool) -> bool {
        if folded {
            !self.folded.contains_key(&fold_name(name))
        } else {
            !self.exact.contains_key(name)
        }
    }

    /// Who uses the name; `None` for a name nobody has and for one only another source of
    /// commands has.
    fn holder(&self, name: &str, folded: bool) -> Option<NameHolder> {
        if folded {
            self.folded.get(&fold_name(name)).cloned().flatten()
        } else {
            self.exact.get(name).cloned()
        }
    }
}

/// The last `depth` parts joined by `/` (`parts.slice(-depth).join('/')`).
pub(super) fn last_parts(parts: &[String], depth: usize) -> String {
    parts
        .get(parts.len().saturating_sub(depth)..)
        .unwrap_or_default()
        .join("/")
}

/// The prefix of each added directory: its folder's name; when two share one, the parent's name
/// before it (`b/cli`), with more parents only while they still match (judgment: the docs name the
/// parent only).
pub(super) fn prefixes_of(directories: &[String]) -> HashMap<String, String> {
    let parts: Vec<Vec<String>> = directories
        .iter()
        .map(|directory| segments_of(directory))
        .collect();
    let joined: Vec<String> = parts.iter().map(|each| each.join("/")).collect();
    let mut found = HashMap::new();
    for (index, (directory, own)) in directories.iter().zip(&parts).enumerate() {
        let mut depth = 1;
        let clashes = |depth: usize| {
            parts
                .iter()
                .zip(&joined)
                .enumerate()
                .any(|(at, (other, other_joined))| {
                    at != index
                        && joined.get(index) != Some(other_joined)
                        && last_parts(other, depth) == last_parts(own, depth)
                })
        };
        while clashes(depth) && depth < own.len() {
            depth += 1;
        }
        found.insert(directory.clone(), last_parts(own, depth));
    }
    found
}

pub(super) fn with_command(mut invocable: JsObject, command: &str) -> JsObject {
    invocable.insert("command".to_owned(), JsValue::from(command));
    invocable
}

/// Nested skills that took a qualified name say which directory they apply to (skills.md, "Load
/// skills in monorepos").
pub(super) fn qualified(mut invocable: JsObject, directory: &str) -> JsObject {
    let note = format!("applies to {directory}");
    let description = match invocable.get("description") {
        None | Some(JsValue::Undefined) => note,
        Some(description) => format!("{} ({note})", crate::js::string_of(description)),
    };
    invocable.insert("description".to_owned(), JsValue::from(description));
    invocable
}

pub(super) enum Placed {
    Resolved(ResolvedFolderSkill),
    Shadowed(ShadowedEntry),
}

pub(super) fn place(
    entry: &ScannedEntry,
    claims: &mut Claims,
    context: &NamingContext<'_>,
) -> Placed {
    let naming = naming_of(entry, context);
    let folded = naming.folded;
    let (mut names, taken): (Vec<String>, Vec<String>) = naming
        .preferred
        .into_iter()
        .partition(|name| claims.free(name, folded));
    let yielded = taken
        .into_iter()
        .map(|name| YieldedName {
            held_by: claims.holder(&name, folded),
            name,
        })
        .collect();
    let used_fallback = names.is_empty();
    if used_fallback {
        names = naming
            .fallback
            .into_iter()
            .filter(|name| claims.free(name, folded))
            .take(1)
            .collect();
    }
    let path = text_of(&entry.invocable, "path").map(str::to_owned);
    let Some(command) = names.first().cloned() else {
        return Placed::Shadowed(ShadowedEntry {
            scope: entry.scope,
            command: text_of(&entry.invocable, "command")
                .unwrap_or_default()
                .to_owned(),
            path,
        });
    };
    let holder = NameHolder {
        scope: entry.scope,
        path,
    };
    for name in &names {
        claims.add(name, &holder);
    }
    let base = with_command(entry.invocable.clone(), &command);
    let invocable = if used_fallback {
        qualified_note(base, entry, context)
    } else {
        base
    };
    Placed::Resolved(ResolvedFolderSkill {
        invocable,
        read_body: entry.read_body.clone(),
        scope: entry.scope,
        names,
        yielded,
    })
}

pub(super) fn qualified_note(
    invocable: JsObject,
    entry: &ScannedEntry,
    context: &NamingContext<'_>,
) -> JsObject {
    if is_skill(&invocable) && entry.scope == ScanScope::Nested {
        qualified(
            invocable,
            &relative_below(&context.options.cwd, &entry.base),
        )
    } else {
        invocable
    }
}
