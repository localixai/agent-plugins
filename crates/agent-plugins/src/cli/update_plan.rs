//! Ported from `src/cli/update-plan.ts` at sha256:56b5694de57b, held to its vectors.
//!
//! `claude plugin update <plugin>` as a plan (plugins/cli-reference.md, "plugin update"): "Claude Code
//! prints `Checking for updates for plugin "<plugin>"…`, then the result. When nothing is newer, it
//! prints `<name> is already at the latest version (<version>).` and exits `0`, unless it retries the
//! plugin's dependency install and that install fails". Without `--scope` the plugin is updated "at the
//! most specific scope it's installed at ... local, project, user, then managed"; bare names and the
//! qualified commands are `locate`'s; "When the plugin is already at its latest version, the command
//! can also retry an unfinished dependency install in its cached copy" (plugins/troubleshooting.md,
//! "The packages it lists are not installed": `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` skips the
//! retry); `-y` and `--accept-command` accept "a changed install command from a command-source
//! plugin" (`commandSourceRuns`, `decideAcceptance`). What the docs leave open is in spec/judgments.md.
//!
//! The environment and the digest are ports beside the facts; the install the facts list is the
//! caller's value, read where the TypeScript reads it.

use serde::Deserialize;

use super::command_acceptance::{
    AcceptanceFlags, AcceptanceRequest, CommandAcceptance, DisplayedCommand, decide_acceptance,
    exclusive_accept_flags,
};
use super::install_engines::{InstallEngineFacts, install_engine_check};
use super::plugin_ref::name_of;
use super::records_refusal::records_refusal;
use super::scope::{ChosenOrError, ScopeChoice, ScopedCommand, choose_scope};
use super::update_dependencies::{
    UpdateDependencies, UpdateTarget, dependency_list, update_dependencies,
};
use super::update_locate::{
    LocateArguments, LocateFacts, Located, command_to_accept, failure_line, locate,
};
use crate::js::JsValue;
use crate::marketplace::dependency_install_plan::InstallStep;
use crate::marketplace::install_messages::RefusingCommand;
use crate::marketplace::install_scopes::InstallScope;
use crate::marketplace::update_detection::{
    UpdateCheck, UpdateSubject, check_for_update, up_to_date_message,
};
use crate::marketplace::version_resolution::UNKNOWN_VERSION;
use crate::ports::environment::Environment;
use crate::ports::marketplace::Sha256;
use crate::updates::env_flags::{DISABLE_NONESSENTIAL_TRAFFIC, is_set};

mod types;
pub use types::{
    RetryOutcome, RetryRequest, UpdateArguments, UpdateEffects, UpdateFacts, UpdateRun,
};
use types::{checking, ended, ended_installing, failed, fields_of, succeeded};

/// The members of an install the plan reads.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Install {
    id: String,
    scope: InstallScope,
    #[serde(default)]
    installed_version: Option<String>,
    #[serde(default)]
    dependency_install: Option<String>,
    subject: UpdateSubject,
    #[serde(default)]
    engines: Option<InstallEngineFacts>,
}

/// The dependency plan of an update: its install steps and the lines it prints, or the run that
/// asks for catalog plugins first.
type DependencyPlan = Result<(Vec<InstallStep>, Vec<String>), UpdateRun>;

/// The dependency plan of the update.
fn dependencies_of(
    install: &Install,
    argument: &str,
    facts: &UpdateFacts,
    env: &dyn Environment,
) -> Result<DependencyPlan, String> {
    let target = UpdateTarget {
        id: install.id.clone(),
        scope: install.scope,
    };
    Ok(
        match update_dependencies(&target, facts.graph.as_ref(), env)? {
            UpdateDependencies::Needs { needs } => Err(UpdateRun::Needs {
                before: checking(argument),
                needs,
            }),
            UpdateDependencies::Planned { steps, lines } => Ok((steps, lines)),
        },
    )
}

/// The latest-version result, with the dependency-install retry when it is due.
fn at_latest(
    install: &Install,
    argument: &str,
    facts: &UpdateFacts,
    env: &dyn Environment,
) -> Result<UpdateRun, String> {
    let (steps, lines) = match dependencies_of(install, argument, facts, env)? {
        Ok(planned) => planned,
        Err(needs) => return Ok(needs),
    };
    let version = install
        .installed_version
        .as_deref()
        .unwrap_or(UNKNOWN_VERSION);
    let latest = with_dependencies(
        &up_to_date_message(&name_of(&install.id), version),
        &steps,
        &lines,
    );
    let fields = fields_of(&install.id, install.scope);
    let installing = steps_of(steps);
    let unfinished = install.dependency_install.as_deref() == Some("unfinished");
    if !unfinished || is_set(env, DISABLE_NONESSENTIAL_TRAFFIC) {
        return Ok(ended_installing(
            succeeded(&latest, fields),
            checking(argument),
            installing,
        ));
    }
    let retry = RetryRequest {
        id: install.id.clone(),
        scope: install.scope,
        argument: argument.to_owned(),
        latest,
        fields,
        dependencies: installing,
    };
    Ok(UpdateRun::Retry {
        before: checking(argument),
        retry,
    })
}

/// The success line with the dependencies listed, then the lines about the unresolved ones.
fn with_dependencies(line: &str, steps: &[InstallStep], lines: &[String]) -> String {
    let mut all = vec![format!("{line}{}", dependency_list(steps))];
    all.extend(lines.iter().cloned());
    all.join("\n")
}

fn steps_of(steps: Vec<InstallStep>) -> Option<Vec<InstallStep>> {
    if steps.is_empty() { None } else { Some(steps) }
}

/// The result once the host has retried the dependency install: the failure fails the command, the success leaves the latest-version line.
#[must_use]
pub fn conclude_retry(request: RetryRequest, outcome: &RetryOutcome) -> UpdateRun {
    let before = checking(&request.argument);
    if outcome.ok {
        return ended_installing(
            succeeded(&request.latest, request.fields),
            before,
            request.dependencies,
        );
    }
    let reason = outcome.reason.as_deref().unwrap_or_default();
    let line = failure_line(&request.argument, reason);
    ended(
        failed(&line, "dependency_install_failed", request.fields),
        before,
    )
}

/// The run that stops at the command: the question or the refusal; `None` when it runs.
fn stopped_at(
    acceptance: CommandAcceptance,
    install: &Install,
    shown: &DisplayedCommand,
    argument: &str,
) -> Option<UpdateRun> {
    let mut before = checking(argument);
    before.push(shown.command.clone());
    match acceptance {
        CommandAcceptance::Run { .. } => None,
        CommandAcceptance::Ask { prompt, .. } => Some(UpdateRun::Prompt { before, prompt }),
        CommandAcceptance::Line {
            line,
            shown_command,
            ..
        } => {
            let mut fields = fields_of(&install.id, install.scope);
            let shown = crate::js::value::to_js_value(&shown_command).unwrap_or(JsValue::Undefined);
            fields.insert("shownCommand".to_owned(), shown);
            Some(ended(failed(&line, "command_not_accepted", fields), before))
        }
    }
}

/// The ports the plan asks.
struct Hosts<'a> {
    env: &'a dyn Environment,
    sha256: &'a dyn Sha256,
}

async fn update_to(
    raw: &JsValue,
    install: &Install,
    to: String,
    args: &UpdateArguments,
    facts: &UpdateFacts,
    hosts: &Hosts<'_>,
) -> Result<UpdateRun, String> {
    if let Some(shown) = command_to_accept(raw, hosts.env) {
        let request = AcceptanceRequest {
            shown: shown.clone(),
            catalog: facts.catalog.clone(),
            flags: AcceptanceFlags {
                yes: args.yes.filter(|yes| *yes),
                accept_command: args.accept_command.clone(),
            },
            session: facts.session,
            tty: facts.tty,
            answer: facts.answer,
        };
        let acceptance = decide_acceptance(&request, hosts.sha256).await;
        if let Some(stopped) = stopped_at(acceptance, install, &shown, &args.plugin) {
            return Ok(stopped);
        }
    }
    let (steps, lines) = match dependencies_of(install, &args.plugin, facts, hosts.env)? {
        Ok(planned) => planned,
        Err(needs) => return Ok(needs),
    };
    let message = with_dependencies(
        &format!(
            "Successfully updated plugin: {} to version {to} (scope: {})",
            name_of(&install.id),
            install.scope.as_str()
        ),
        &steps,
        &lines,
    );
    Ok(UpdateRun::Ended {
        before: checking(&args.plugin),
        output: succeeded(&message, fields_of(&install.id, install.scope)),
        update: Some(UpdateEffects {
            id: install.id.clone(),
            scope: install.scope,
            to,
            from: install.installed_version.clone(),
        }),
        dependencies: steps_of(steps),
    })
}

/// What `claude plugin update` prints and does.
///
/// # Errors
///
/// The install located is not an install's shape.
pub async fn plan_plugin_update(
    args: &UpdateArguments,
    facts: &UpdateFacts,
    env: &dyn Environment,
    sha256: &dyn Sha256,
) -> Result<UpdateRun, String> {
    let chosen = match choose_scope(ScopedCommand::Update, args.scope.as_deref()) {
        ChosenOrError::Error(output) => return Ok(ended(output, Vec::new())),
        ChosenOrError::Choice(ScopeChoice::Scope { scope }) => Some(scope),
        ChosenOrError::Choice(ScopeChoice::AutoDetect { .. } | ScopeChoice::AllScopes { .. }) => {
            None
        }
    };
    let flags = AcceptanceFlags {
        yes: args.yes,
        accept_command: args.accept_command.clone(),
    };
    if let Some(exclusive) = exclusive_accept_flags(&flags) {
        return Ok(ended(exclusive, Vec::new()));
    }
    if let Some(records) = records_refusal(
        RefusingCommand::Update,
        &args.plugin,
        facts.unreadable_records.as_deref(),
    ) {
        return Ok(ended(records, Vec::new()));
    }
    let located = locate(
        &LocateArguments {
            plugin: args.plugin.clone(),
        },
        &LocateFacts {
            installs: facts.installs.clone(),
        },
        chosen,
    );
    let raw = match located {
        Located::End { end } => return Ok(ended(end, Vec::new())),
        Located::Install { install } => install,
    };
    let install = Install::deserialize(raw.clone()).map_err(|problem| problem.to_string())?;
    let verdict = check_for_update(
        &install.subject,
        install.installed_version.as_deref(),
        sha256,
    )
    .await;
    // A newer version outside its `engines` range is not one to move to (spec §2.4).
    let fits = install_engine_check(&install.id, install.engines.as_ref())
        .refusal
        .is_none();
    if verdict.check == UpdateCheck::NewCopy && fits {
        update_to(
            &raw,
            &install,
            verdict.version,
            args,
            facts,
            &Hosts { env, sha256 },
        )
        .await
    } else {
        at_latest(&install, &args.plugin, facts, env)
    }
}

crate::registry::exports! {
    "cli/update-plan" {
        "concludeRetry" => ok |request: RetryRequest, outcome: RetryOutcome| conclude_retry(request, &outcome);
    }
}
