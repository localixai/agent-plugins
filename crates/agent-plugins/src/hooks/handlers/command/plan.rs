//! Ported from `src/hooks/handlers/command/plan.ts` at sha256:860f16854f05, held to its vectors.
//!
//! What a command hook runs (hooks.md, "Exec form and shell form", "Reference scripts by path"):
//! the form, the placeholders, the checks and the exported variables are `loading/resolve`'s
//! `resolveHookCommand`; this file only says which plugin, which user options and which host
//! defaults a handler gets.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::format::issues::PluginIssue;
use crate::hooks::handlers::context::RunContext;
use crate::js;
use crate::loading::resolve::hook_command::{
    HookCommandHandler, HookCommandOptions, HookCommandResolution, resolve_hook_command,
};
use crate::loading::resolve::substitute::SubstitutionScope;
use crate::loading::resolve::user_config::ResolvedUserConfig;
use crate::loading::resolve::without_plugin::locations_without_plugin;
use crate::ports::command_runner::{CommandSpec, ShellKind};
use crate::ports::environment::Environment;
use crate::ports::locations::Locations;

/// The members of a registered `command` handler the plan reads.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanEntry {
    /// The event it fires on.
    pub event: String,
    /// The plugin's full id; none for a hook of no plugin.
    #[serde(default)]
    pub plugin_id: Option<String>,
    /// The official handler object.
    pub handler: HookCommandHandler,
}

/// A spec to run with its exported variables, or none and the issues that say why.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandPlan {
    /// What to run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spec: Option<CommandSpec>,
    /// The path variables (and a plugin's options) the process gets on top of its environment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exported: Option<IndexMap<String, String>>,
    /// Set when the program would start nothing: the run is a failure to start, with this message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_started: Option<String>,
    /// Set when the hook does not run and the conversation view is told why, naming the event.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    /// The issues.
    pub issues: Vec<PluginIssue>,
}

/// What `${...}` in this handler's `command` and `args` resolve against; `locations` is the
/// host's, or `locationsWithoutPlugin`'s for a hook of no plugin.
fn substitution_scope<'a, L: Locations>(
    entry: &PlanEntry,
    context: &RunContext<'a>,
    locations: L,
) -> SubstitutionScope<L, &'a dyn Environment> {
    let plugin_id = entry.plugin_id.clone();
    let user_config = match (&plugin_id, context.user_config_of) {
        (Some(id), Some(user_config_of)) => user_config_of(id),
        (None | Some(_), _) => ResolvedUserConfig::default(),
    };
    SubstitutionScope {
        plugin_id: plugin_id.unwrap_or_default(),
        locations,
        environment: &*context.ports.environment,
        user_config,
        windows: context.windows,
        extra: None,
        extra_paths: None,
        shell_paths: None,
        signal: Some(context.signal.clone()),
    }
}

/// "PowerShell hooks and exec-form hooks run without it": only a shell-form Bash hook is wrapped.
const fn prefixed(shell: ShellKind) -> bool {
    match shell {
        ShellKind::Bash => true,
        ShellKind::Powershell => false,
    }
}

/// A POSIX single-quoted word: an embedded `'` is written `'\''`.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// `CLAUDE_CODE_SHELL_PREFIX` (env-vars.md; Agent Plugins Extended §7.3.2.3 item 5, J7.66): a
/// shell-form Bash hook runs as `<prefix> '<command>'`, the whole command line the one shell-quoted
/// argument the wrapper re-runs (`exec bash -c "$1"`); the prefix is written as the user set it.
fn with_shell_prefix(spec: CommandSpec, environment: &(impl Environment + ?Sized)) -> CommandSpec {
    let prefix = environment.get("CLAUDE_CODE_SHELL_PREFIX");
    let Some(prefix) = prefix.filter(|prefix| !js::trim(prefix).is_empty()) else {
        return spec;
    };
    let CommandSpec::Shell { command, shell } = spec else {
        return spec;
    };
    if !prefixed(shell) {
        return CommandSpec::Shell { command, shell };
    }
    CommandSpec::Shell {
        command: format!("{prefix} {}", quoted(&command)),
        shell,
    }
}

/// `resolveHookCommand` over this handler's scope.
async fn resolve<L: Locations + Clone>(
    entry: &PlanEntry,
    context: &RunContext<'_>,
    locations: L,
) -> HookCommandResolution {
    let scope = substitution_scope(entry, context, locations);
    let options = HookCommandOptions {
        path: Some(format!("hooks.{}", entry.event)),
        default_shell: Some(context.default_shell),
        of_plugin: Some(entry.plugin_id.is_some()),
        event: Some(entry.event.clone()),
    };
    resolve_hook_command(&entry.handler, &scope, &options).await
}

/// The plan of one command handler; issues are on `hooks.<event>.command` and `.args[i]`.
pub async fn plan_command(entry: &PlanEntry, context: &RunContext<'_>) -> CommandPlan {
    let locations: &dyn Locations = &*context.ports.locations;
    let HookCommandResolution {
        resolved,
        not_started,
        notice,
        issues,
    } = match entry.plugin_id {
        None => resolve(entry, context, locations_without_plugin(locations)).await,
        Some(_) => resolve(entry, context, locations).await,
    };
    let (spec, exported) = match resolved {
        None => (None, None),
        Some(resolved) => {
            let spec = with_shell_prefix(resolved.spec, &*context.ports.environment);
            let exported = resolved
                .environment
                .into_iter()
                .filter_map(|(name, value)| value.as_str().map(|text| (name, text.to_owned())))
                .collect();
            (Some(spec), Some(exported))
        }
    };
    CommandPlan {
        spec,
        exported,
        not_started,
        notice,
        issues,
    }
}
