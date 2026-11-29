//! Ported from `src/rules/decide/auto-dropped.ts` at sha256:f818c42f5d19, held to its vectors.
//!
//! permission-modes.md, "How the classifier evaluates actions": "On entering auto mode, broad allow
//! rules that grant arbitrary code execution are dropped": a blanket `Bash(*)` or `PowerShell(*)`,
//! wildcarded interpreters like `Bash(python*)`, package-manager run commands, `Agent` allow rules
//! and `Monitor` allow rules; from 2.1.330 also a wrapper followed only by a wildcard, a shell rule
//! that starts with a wildcard and some wildcarded paths (Agent Plugins Extended §13.9.4 item 3).
//! "Narrow rules like `Bash(npm test)` stay in effect", and the dropped rules come back when auto
//! mode is left (they are only left out of this view of the rules).

use std::sync::LazyLock;

use regex::Regex;

use super::behavior::is_allow_rule;
use crate::js::{Pattern, SPACE_CLASS, regex_test};
use crate::rules::bash::text_pattern::text_pattern_of;
use crate::rules::bash::wrappers::is_wrapper_name;
use crate::rules::types::PermissionRule;

/// A bare rule (`Bash(*)` reads as bare; `PowerShell(*)` is the pattern `*`, handled below) on one
/// of the tools whose every use runs code.
const BARE_TOOLS: [&str; 4] = ["Bash", "PowerShell", "Agent", "Monitor"];

/// The docs name `python`; the others are the same kind of interpreter, and the shell wrappers
/// `bash`, `sh` and `zsh` (with their `-c` forms) are the "shell-wrapper prefixes" of
/// settings-reference.md, `autoMode.classifyAllShell` (spec/judgments.md).
const INTERPRETERS: [&str; 8] = [
    "python", "python3", "node", "ruby", "perl", "bash", "sh", "zsh",
];

/// The docs say "package-manager run commands" without naming the managers (spec/judgments.md):
/// `/^(?:npm|yarn|pnpm|bun) run\b/`.
static PACKAGE_RUN: Pattern =
    LazyLock::new(|| Regex::new(r"^(?:npm|yarn|pnpm|bun) run(?-u:\b)").ok());

const SHELL_TOOLS: [&str; 2] = ["Bash", "PowerShell"];

/// `/^(\S+?)(?::\*| \*)$/`.
static BARE_WRAPPER: Pattern =
    LazyLock::new(|| Regex::new(&format!(r"^([^{SPACE_CLASS}]+?)(?::\*| \*)$")).ok());

/// 2.1.330: "a wrapper followed only by a wildcard (`Bash(timeout *)`)", the legacy `:*` included.
fn bare_wrapper(pattern: &str) -> bool {
    BARE_WRAPPER
        .as_ref()
        .and_then(|regex| regex.captures(pattern))
        .is_some_and(|parts| {
            is_wrapper_name(parts.get(1).map(|part| part.as_str()).unwrap_or_default())
        })
}

/// 2.1.330: "some wildcarded paths (`Bash($HOME/bin/*)`, `PowerShell(C:\tools\x.exe *)`)". Judgment
/// (spec/judgments.md): a rule whose program is an absolute or home-anchored path (`/`, `~`,
/// `$HOME`, a drive letter) and that holds a wildcard; a relative path stays.
static ANCHORED_PATH: Pattern =
    LazyLock::new(|| Regex::new(r"^(?:/|~|\$HOME(?-u:\b)|\$\{HOME\}|[A-Za-z]:[\\/])").ok());

fn wildcarded_path(pattern: &str) -> bool {
    pattern.contains('*') && regex_test(&ANCHORED_PATH, pattern)
}

/// Whether a Bash or PowerShell allow pattern is one auto mode drops (J13.24, §13.9.4 item 3).
fn broad_shell_pattern(pattern: &str) -> bool {
    pattern == "*"
        || pattern.starts_with('*')
        || wildcarded_interpreter(pattern)
        || regex_test(&PACKAGE_RUN, pattern)
        || bare_wrapper(pattern)
        || wildcarded_path(pattern)
}

/// `text.replace(/:?\*+$/, '')`.
fn without_trailing_stars(text: &str) -> &str {
    let stars = text.trim_end_matches('*');
    if stars.len() == text.len() {
        return text;
    }
    stars.strip_suffix(':').unwrap_or(stars)
}

fn wildcarded_interpreter(pattern: &str) -> bool {
    let program = without_trailing_stars(pattern.split(' ').next().unwrap_or_default());
    pattern.contains('*') && INTERPRETERS.contains(&program)
}

/// Whether `rule` is an allow rule auto mode drops. With `autoMode.classifyAllShell` "auto mode
/// suspends every shell allow rule" as well (settings-reference.md), `Bash(npm test)` included.
#[must_use]
pub fn is_dropped_in_auto(rule: &PermissionRule, classify_all_shell: bool) -> bool {
    if !is_allow_rule(rule) {
        return false;
    }
    let tool = rule.value.tool_name.as_str();
    if classify_all_shell && SHELL_TOOLS.contains(&tool) {
        return true;
    }
    if rule.specifier.is_none() {
        return BARE_TOOLS.contains(&tool);
    }
    SHELL_TOOLS.contains(&tool) && text_pattern_of(rule).is_some_and(broad_shell_pattern)
}

crate::registry::exports! {
    "rules/decide/auto-dropped" {
        "isDroppedInAuto" => ok |rule: PermissionRule, classify_all_shell: Option<bool>| is_dropped_in_auto(&rule, classify_all_shell.unwrap_or(false));
    }
}

#[cfg(test)]
mod tests {
    use super::{bare_wrapper, wildcarded_path, without_trailing_stars};

    #[test]
    fn a_wrapper_followed_only_by_a_wildcard_is_bare() {
        assert!(bare_wrapper("timeout *"));
        assert!(bare_wrapper("nohup:*"));
        assert!(!bare_wrapper("timeout 5 *"));
        assert!(!bare_wrapper("npm *"));
    }

    #[test]
    fn an_anchored_wildcarded_path_is_dropped() {
        assert!(wildcarded_path("$HOME/bin/*"));
        assert!(wildcarded_path("C:\\tools\\x.exe *"));
        assert!(wildcarded_path("~/x *"));
        assert!(!wildcarded_path("$HOMEX/bin/*"));
        assert!(!wildcarded_path("bin/*"));
    }

    #[test]
    fn trailing_stars_go_with_one_colon_before_them() {
        assert_eq!(without_trailing_stars("python:**"), "python");
        assert_eq!(without_trailing_stars("python*"), "python");
        assert_eq!(without_trailing_stars("python:"), "python:");
        assert_eq!(without_trailing_stars("a::*"), "a:");
    }
}
