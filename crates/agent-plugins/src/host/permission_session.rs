//! Ported from `src/host/permission-session.ts` at sha256:a365444ebb7b, held to its vectors.
//!
//! The rules, the starting mode and the session facts of the permission settings as the input of
//! `decide` (docs/API.md, "Permissions in a session"): where the settings (layer 3) and the rules
//! (layer 3) meet. Pure over the settings policy (`PermissionsPolicy`, with its `starting_mode`) and
//! what the host knows of the launch; the launch's match context is kept as the host wrote it.

use indexmap::IndexSet;
use serde::Serialize;

use crate::format::issues::PluginIssue;
use crate::js::JsValue;
use crate::rules::decide::context::PermissionMode;
use crate::rules::parse::{RuleOrigin, parse_rule};
use crate::rules::types::{PermissionBehavior, PermissionRule, RuleSource};
use crate::settings::layers::PolicyScope;
use crate::settings::permissions::default_mode::{LaunchSurface, StartInput, StartingMode};
use crate::settings::permissions::managed_only::SettingsRule;
use crate::settings::permissions::policy::PermissionsPolicy;

/// Where a settings file's rules are written, for the parser and the path anchors (permissions.md,
/// "Settings precedence").
fn rule_source(scope: PolicyScope) -> RuleSource {
    match scope {
        PolicyScope::Managed => RuleSource::Managed,
        PolicyScope::Parent => RuleSource::EmbedderManaged,
        PolicyScope::Flag => RuleSource::FlagSettings {
            file: "--settings".to_owned(),
        },
        PolicyScope::Local => RuleSource::Local,
        PolicyScope::Project | PolicyScope::AddDir => RuleSource::Project,
        PolicyScope::User => RuleSource::User,
    }
}

/// Rules the launch adds: `--allowedTools` and `--disallowedTools` (permissions.md, "Settings
/// precedence").
#[derive(Clone, Debug, Default)]
pub struct CommandLineRules {
    /// `--allowedTools`.
    pub allowed: Option<Vec<String>>,
    /// `--disallowedTools`.
    pub disallowed: Option<Vec<String>>,
}

/// What a session's permissions start from.
pub struct PermissionSessionInput<'a> {
    /// The settings' `PermissionsPolicy`.
    pub policy: &'a PermissionsPolicy,
    /// The launch, handed to the policy.
    pub start: StartInput,
    /// The folders rules are read against; the settings' `additionalDirectories` are added to the
    /// session's own.
    pub paths: JsValue,
    /// The rest of the match context.
    pub match_context: JsValue,
    /// The launch's rules.
    pub command_line: Option<CommandLineRules>,
    /// A `--permission-prompt-tool` or an SDK `canUseTool` callback answers what would prompt; not
    /// asked under `permissions.denyInsteadOfPrompting`.
    pub permission_callback: Option<bool>,
    /// Someone can answer a prompt in this session. Defaults to a `terminal` surface; a host with
    /// its own approval interface (a web or desktop chat) says `true` without claiming to be a
    /// terminal, which would also give it the built-in `auto` default (spec/judgments.md).
    pub interactive: Option<bool>,
}

/// A mode the settings name (`PermissionMode`): `starting_mode` names one of the six.
fn mode_of(name: &str) -> PermissionMode {
    match name {
        "acceptEdits" => PermissionMode::AcceptEdits,
        "bypassPermissions" => PermissionMode::BypassPermissions,
        "plan" => PermissionMode::Plan,
        "dontAsk" => PermissionMode::DontAsk,
        "auto" => PermissionMode::Auto,
        _ => PermissionMode::Default,
    }
}

/// A behaviour the settings name (`allow`, `deny` or `ask`).
fn behavior_of(name: &str) -> PermissionBehavior {
    match name {
        "allow" => PermissionBehavior::Allow,
        "deny" => PermissionBehavior::Deny,
        _ => PermissionBehavior::Ask,
    }
}

/// A rule the launch adds, with its behaviour.
struct Written<'a> {
    behavior: PermissionBehavior,
    text: &'a str,
}

/// What `decide` takes besides the call: the mode, the rules and the facts the settings decide
/// (`DecideContext`, the fields a session sets).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the package's JSON shape: one fact per flag"
)]
pub struct DecideContext {
    mode: PermissionMode,
    rules: Vec<PermissionRule>,
    #[serde(rename = "match")]
    match_context: JsValue,
    auto_available: bool,
    bypass_available: bool,
    interactive: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    permission_callback: Option<bool>,
    cannot_prompt: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    deny_instead_of_prompting: Option<bool>,
    use_auto_mode_during_plan: bool,
    classify_all_shell: bool,
    repository_directories: Vec<String>,
    block_reads_outside_working_directories: bool,
    block_writes_outside_working_directories: bool,
}

/// A start the settings allow or refuse (`StartedPermissions`).
#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StartedPermissions {
    /// The session's mode, the context `decide` reads, the start notices and the issues.
    Started {
        /// The mode.
        mode: PermissionMode,
        /// What `decide` takes besides the call.
        context: DecideContext,
        /// The notices the session shows at its start, verbatim from the docs.
        notices: Vec<String>,
        /// The issues.
        issues: Vec<PluginIssue>,
    },
    /// Why the settings refuse the start.
    Refused {
        /// The reason.
        reason: String,
    },
}

/// The rules of the settings and the launch, parsed.
fn parsed(
    entries: &[SettingsRule],
    command_line: &CommandLineRules,
    managed_only: bool,
) -> (Vec<PermissionRule>, Vec<PluginIssue>) {
    let mut cli: Vec<Written<'_>> = Vec::new();
    // "ignores `--allowedTools`" under `allowManagedPermissionRulesOnly`; `--disallowedTools` still applies.
    if !managed_only {
        cli.extend(text_rules(
            PermissionBehavior::Allow,
            command_line.allowed.as_deref(),
        ));
    }
    cli.extend(text_rules(
        PermissionBehavior::Deny,
        command_line.disallowed.as_deref(),
    ));
    let results = entries
        .iter()
        .map(|entry| {
            let at = RuleOrigin {
                behavior: behavior_of(entry.behavior),
                source: rule_source(entry.scope),
            };
            parse_rule(&entry.text, &at)
        })
        .chain(cli.iter().map(|entry| {
            let at = RuleOrigin {
                behavior: entry.behavior,
                source: RuleSource::Cli,
            };
            parse_rule(entry.text, &at)
        }));
    let mut rules = Vec::new();
    let mut issues = Vec::new();
    for result in results {
        rules.extend(result.rule);
        issues.extend(result.issues);
    }
    (rules, issues)
}

fn text_rules(
    behavior: PermissionBehavior,
    texts: Option<&[String]>,
) -> impl Iterator<Item = Written<'_>> {
    texts
        .unwrap_or_default()
        .iter()
        .map(move |text| Written { behavior, text })
}

/// `{ ...input.match, paths: { ...paths, additionalDirectories } }`.
fn match_of(input: &PermissionSessionInput<'_>, additional: Vec<String>) -> JsValue {
    let mut paths = input.paths.as_object().cloned().unwrap_or_default();
    paths.insert(
        "additionalDirectories".to_owned(),
        additional
            .into_iter()
            .map(JsValue::String)
            .collect::<Vec<_>>()
            .into(),
    );
    let mut context = input.match_context.as_object().cloned().unwrap_or_default();
    context.insert("paths".to_owned(), paths.into());
    context.into()
}

/// Starts the permission side of a session: the mode, then the context `decide` reads. A start the
/// settings refuse (`--dangerously-skip-permissions` with `disableBypassPermissionsMode`, a
/// background bypass request nobody accepted) comes back as `refused`.
pub fn start_permissions(input: &PermissionSessionInput<'_>) -> StartedPermissions {
    let policy = input.policy;
    let (mode, auto_available, bypass_available, notices, start_issues) =
        match policy.starting_mode(&input.start) {
            StartingMode::Refused { reason } => return StartedPermissions::Refused { reason },
            StartingMode::Started {
                mode,
                bypass_available,
                auto_available,
                notices,
                issues,
                ..
            } => (
                mode_of(mode),
                auto_available,
                bypass_available,
                notices,
                issues,
            ),
        };
    let (rules, issues) = parsed(
        &policy.rules,
        &input.command_line.clone().unwrap_or_default(),
        policy.managed_rules_only,
    );
    let directories = &policy.additional_directories;
    let own: Vec<String> = input
        .paths
        .get("additionalDirectories")
        .and_then(JsValue::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let additional: IndexSet<String> = own
        .into_iter()
        .chain(directories.iter().map(|each| each.path.clone()))
        .collect();
    let surface = input.start.surface();
    let interactive = input
        .interactive
        .unwrap_or(surface == LaunchSurface::Terminal);
    // `permissions.denyInsteadOfPrompting`: "Claude Code doesn't ask your `canUseTool` callback or
    // `--permission-prompt-tool`" (settings-reference.md, "What else `denyInsteadOfPrompting` stops").
    let unprompted = policy.deny_instead_of_prompting;
    let callback = input.permission_callback == Some(true) && !unprompted;
    let auto_mode = &policy.auto_mode;
    let context = DecideContext {
        mode,
        rules,
        match_context: match_of(input, additional.into_iter().collect()),
        auto_available,
        bypass_available,
        interactive,
        permission_callback: callback.then_some(true),
        // "`claude -p` and Agent SDK runs ... Calls needing approval are denied unless you approve
        // them with an allow rule, hook, `canUseTool` callback, or `--permission-prompt-tool`."
        cannot_prompt: surface == LaunchSurface::Headless && !callback && !interactive,
        deny_instead_of_prompting: unprompted.then_some(true),
        use_auto_mode_during_plan: auto_mode.use_auto_mode_during_plan,
        classify_all_shell: auto_mode.classify_all_shell,
        repository_directories: directories
            .iter()
            .filter(|each| each.repository_only)
            .map(|each| each.path.clone())
            .collect(),
        block_reads_outside_working_directories: policy.block_reads_outside_working_directories,
        block_writes_outside_working_directories: policy.block_writes_outside_working_directories,
    };
    StartedPermissions::Started {
        mode,
        context,
        notices: notices.into_iter().map(str::to_owned).collect(),
        issues: start_issues.into_iter().chain(issues).collect(),
    }
}
