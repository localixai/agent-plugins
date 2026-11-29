//! The replay is exact about what it covers: every export the vectors record (a vector file's
//! module and each line's `fn`) is replayed by the registry (`agent_plugins::registry`) or named,
//! with the reason, in `not_replayed.txt`; and that list names nothing the registry replays now
//! or the vectors no longer record. A hole cannot hide: a port that forgets an export in its
//! `exports!` block, or a list entry left behind after one is ported, fails here.
//!
//! The other direction, an export of the registry no test records, is a report: a constant no
//! test reads is checked by the crate's unit tests or not at all, and a function is named so a
//! test can be written for it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use agent_plugins::registry::MODULES;
use serde_json::Value;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `<module>#<fn>` of every recorded call, from `tests/vectors/` (the `js/` oracles aside).
fn recorded() -> BTreeSet<String> {
    let root = crate_dir().join("tests/vectors");
    let mut names = BTreeSet::new();
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path != root.join("js") {
                    folders.push(path);
                }
                continue;
            }
            if path
                .extension()
                .is_some_and(|extension| extension == "jsonl")
            {
                names.extend(functions_in(&root, &path));
            }
        }
    }
    names
}

fn functions_in(root: &Path, path: &Path) -> BTreeSet<String> {
    let module = path
        .strip_prefix(root)
        .expect("a vector file is under the vectors")
        .with_extension("")
        .to_string_lossy()
        .replace('\\', "/");
    let text = std::fs::read_to_string(path).expect("a vector file reads");
    text.lines()
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_str::<Value>(line).expect("a vector line is JSON"))
        .filter_map(|line| line["fn"].as_str().map(|name| format!("{module}#{name}")))
        .collect()
}

fn replayed() -> BTreeSet<String> {
    MODULES
        .iter()
        .flat_map(|module| {
            module
                .functions
                .iter()
                .map(move |function| format!("{}#{function}", module.name))
        })
        .collect()
}

/// The names `not_replayed.txt` lists: each line `<module>#<fn> — <why>` (or `<folder>/** — <why>`),
/// `#` lines comments.
fn listed() -> BTreeSet<String> {
    let path = crate_dir().join("tests/differential/not_replayed.txt");
    let text = std::fs::read_to_string(path).expect("not_replayed.txt reads");
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split_whitespace().next().unwrap_or(line).to_owned())
        .collect()
}

fn lines(title: &str, names: &BTreeSet<String>, out: &mut String) {
    if names.is_empty() {
        return;
    }
    out.push_str(title);
    out.push('\n');
    for name in names {
        out.push_str("  ");
        out.push_str(name);
        out.push('\n');
    }
}

/// Whether a line of `not_replayed.txt` names `name`: the name itself, or a folder of modules
/// (`mods/**`) the crate does not port, every module under it.
fn covers(entry: &str, name: &str) -> bool {
    entry
        .strip_suffix("**")
        .map_or(entry == name, |folder| name.starts_with(folder))
}

#[test]
fn every_recorded_export_is_replayed_or_listed() {
    let (recorded, replayed, listed) = (recorded(), replayed(), listed());
    let is_listed = |name: &String| listed.iter().any(|entry| covers(entry, name));
    let mut report = String::new();
    let holes = recorded
        .iter()
        .filter(|name| !replayed.contains(*name) && !is_listed(name))
        .cloned()
        .collect();
    lines(
        "recorded, neither replayed nor in not_replayed.txt (add it to its port's `exports!`, or \
         list it with the reason):",
        &holes,
        &mut report,
    );
    let ported = listed
        .iter()
        .filter(|entry| replayed.iter().any(|name| covers(entry, name)))
        .cloned()
        .collect();
    lines(
        "in not_replayed.txt but replayed now (remove or narrow the line):",
        &ported,
        &mut report,
    );
    let gone = listed
        .iter()
        .filter(|entry| !recorded.iter().any(|name| covers(entry, name)))
        .cloned()
        .collect();
    lines(
        "in not_replayed.txt but no longer recorded (remove the line):",
        &gone,
        &mut report,
    );
    assert!(report.is_empty(), "{report}");
}

/// Whether the TypeScript module declares `name` as a function: what the recorder wraps
/// (`scripts/rust/recorder/transform.ts`), an `export function` or an exported `const` whose
/// value is an arrow or function expression.
fn is_function(module: &str, name: &str) -> bool {
    let path = crate_dir().join("../../src").join(format!("{module}.ts"));
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let declared = [
        format!("export function {name}("),
        format!("export function {name}<"),
        format!("export async function {name}("),
        format!("export async function {name}<"),
    ];
    if declared.iter().any(|head| text.contains(head.as_str())) {
        return true;
    }
    let head = format!("export const {name} = ");
    text.split_once(head.as_str()).is_some_and(|(_, value)| {
        value.starts_with("async ")
            || value.starts_with("function")
            || value.starts_with('(')
            || value.starts_with('<')
            || value
                .split_once("=>")
                .is_some_and(|(before, _)| before.chars().all(|c| c.is_alphanumeric() || c == ' '))
    })
}

#[test]
fn report_exports_never_recorded() {
    let recorded = recorded();
    let never: Vec<String> = replayed()
        .into_iter()
        .filter(|name| !recorded.contains(name))
        .collect();
    let functions: Vec<&String> = never
        .iter()
        .filter(|name| {
            name.split_once('#')
                .is_some_and(|(module, function)| is_function(module, function))
        })
        .collect();
    eprintln!(
        "exported, never recorded: {} ({} functions{}{})",
        never.len(),
        functions.len(),
        if functions.is_empty() { "" } else { ": " },
        functions
            .iter()
            .map(|name| name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    );
}
