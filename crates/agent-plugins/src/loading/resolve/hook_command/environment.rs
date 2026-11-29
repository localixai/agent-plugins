//! Part of the port of `src/loading/resolve/hook-command.ts`: the shell's environment, the
//! substitution policy and a command's warnings.

use super::Run;
use crate::format::issues::{PluginIssue, warning};
use crate::js::{JsObject, JsValue, Pattern, is_whitespace};
use crate::loading::resolve::substitute::{FieldPolicy, UserConfigPolicy};
use crate::loading::resolve::surfaces::{ShellPathsScope, SubstitutionSurface, surface_policy};
use crate::ports::command_runner::ShellKind;
use indexmap::IndexSet;
use regex::Regex;
use std::sync::LazyLock;

/// What each shell does to the exported path variables on a Windows host: a Git Bash hook gets
/// them with forward slashes, as its command text has them; PowerShell keeps the native paths (spec
/// §3.2.4, J3.6; plugins/troubleshooting.md: a Git Bash hook "receives `${CLAUDE_PLUGIN_ROOT}`" with
/// forward slashes). Option values are never touched.
pub(super) const PATH_VARIABLES: [&str; 3] = [
    "CLAUDE_PLUGIN_ROOT",
    "CLAUDE_PLUGIN_DATA",
    "CLAUDE_PROJECT_DIR",
];

pub(super) fn forward_slashes(mut environment: JsObject) -> JsObject {
    for name in PATH_VARIABLES {
        if let Some(JsValue::String(value)) = environment.get_mut(name) {
            *value = value.replace('\\', "/");
        }
    }
    environment
}

pub(super) fn shell_environment(shell: ShellKind, environment: JsObject) -> JsObject {
    match shell {
        ShellKind::Bash => forward_slashes(environment),
        ShellKind::Powershell => environment,
    }
}

/// The surface of each shell: PowerShell rewrites the placeholders, bash gets forward slashes.
pub(super) const fn shell_surface(shell: ShellKind) -> SubstitutionSurface {
    match shell {
        ShellKind::Bash => SubstitutionSurface::HookShell,
        ShellKind::Powershell => SubstitutionSurface::HookPowershell,
    }
}

/// The policy of one surface for this hook: the scope's `shellPaths` sets a bash command's path
/// rendering (`surfacePolicy`; PowerShell's is always a reference), and a hook of no plugin keeps
/// `${user_config.*}` as written.
pub(super) fn policy_of<L, E>(surface: SubstitutionSurface, run: &Run<'_, L, E>) -> FieldPolicy {
    let shell = ShellPathsScope {
        shell_paths: run.scope.shell_paths,
    };
    let policy = surface_policy(surface, shell);
    if run.options.of_plugin == Some(false) {
        FieldPolicy {
            user_config: UserConfigPolicy::Refuse,
            ..policy
        }
    } else {
        policy
    }
}

/// hooks.md, "Reference scripts by path in PowerShell hooks": the bare `$CLAUDE_PROJECT_DIR` form
/// "parses as an undefined local variable" and "Claude Code doesn't rewrite that form; it logs a
/// warning". `$env:NAME` and `${env:NAME}` do not match: the `$` is followed by `env`, not the name.
/// Judgment: the same holds for the other two exported path variables; each name is reported once.
pub(super) static BARE_VARIABLE: Pattern = LazyLock::new(|| {
    Regex::new(r"\$(CLAUDE_(?:PROJECT_DIR|PLUGIN_ROOT|PLUGIN_DATA))(?-u:\b)").ok()
});

pub(super) fn bare_variable_warnings(command: &str, path: &str) -> Vec<PluginIssue> {
    let Some(pattern) = BARE_VARIABLE.as_ref() else {
        return Vec::new();
    };
    let names: IndexSet<&str> = pattern
        .captures_iter(command)
        .filter_map(|found| Some(found.get(1)?.as_str()))
        .collect();
    names
        .into_iter()
        .map(|name| {
            let message = format!(
                "${name} is an undefined variable in PowerShell and resolves to $null. Write ${{{name}}} or $env:{name}."
            );
            warning(path, &message)
        })
        .collect()
}

/// Per shell, what else a shell-form command is checked for.
pub(super) fn shell_checks(shell: ShellKind, command: &str, path: &str) -> Vec<PluginIssue> {
    match shell {
        ShellKind::Bash => Vec::new(),
        ShellKind::Powershell => bare_variable_warnings(command, path),
    }
}

/// hooks.md, "Exec form": "If `command` is a bare name with no path separator and contains
/// whitespace alongside `args`, Claude Code logs a warning because the spawn will fail"; an
/// absolute path with spaces is "a single valid executable" and does not warn.
pub(super) fn bare_name_warning(command: &str, path: &str) -> Vec<PluginIssue> {
    if !command.contains(['\\', '/']) && command.chars().any(is_whitespace) {
        vec![warning(
            path,
            &format!(
                "\"{command}\" is a bare name with whitespace and \"args\" is set, so no executable of that name will start. Move the extra tokens into \"args\"."
            ),
        )]
    } else {
        Vec::new()
    }
}
