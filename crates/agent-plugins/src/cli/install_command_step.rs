//! Ported from `src/cli/install-command-step.ts` at sha256:7b8d6b9e3a81, held to its vectors.
//!
//! The step of `claude plugin install` that stops at a displayed command (plugins/cli-reference.md,
//! "Accept a displayed install command"): a command-source or `headersHelper` entry prints its
//! command and needs `-y`, the answer to the question, or the digest `--accept-command` names.

use super::command_acceptance::{
    AcceptanceFlags, AcceptanceRequest, CommandAcceptance, DisplayedCommand, ShownCommand,
    decide_acceptance,
};
use super::install_lookup::displayed_of;
use super::install_plan::{InstallFound, InstallRun};
use super::install_start::PendingInstall;
use super::result::{Extras, ResultFields, command_failed};
use crate::js::JsValue;
use crate::js::value::to_js_value;
use crate::marketplace::dependency_graph::CatalogPlugin;
use crate::marketplace::install_scopes::InstallScope;
use crate::ports::marketplace::Sha256;

fn shown_fields(shown: &ShownCommand, id: &str, scope: InstallScope) -> ResultFields {
    [
        ("pluginId".to_owned(), JsValue::from(id)),
        ("scope".to_owned(), JsValue::from(scope.as_str())),
        (
            "shownCommand".to_owned(),
            to_js_value(shown).unwrap_or_default(),
        ),
    ]
    .into_iter()
    .collect()
}

/// What `notRun` reads of where the command stopped.
struct NotRun<'a> {
    id: &'a str,
    scope: InstallScope,
    before: &'a [String],
    command: &'a str,
}

/// A run that printed the command and did not run it.
fn not_run(line: &str, shown: &ShownCommand, context: &NotRun<'_>) -> InstallRun {
    let mut before = context.before.to_vec();
    before.push(context.command.to_owned());
    InstallRun::Ended {
        before,
        output: command_failed(
            "install",
            line,
            Extras {
                failure_code: Some("command_not_accepted".to_owned()),
                fields: Some(shown_fields(shown, context.id, context.scope)),
            },
        ),
        effects: None,
    }
}

async fn acceptance_of(
    shown: &DisplayedCommand,
    pending: &PendingInstall,
    found: &InstallFound,
    sha256: &dyn Sha256,
) -> CommandAcceptance {
    decide_acceptance(
        &AcceptanceRequest {
            shown: shown.clone(),
            catalog: found.catalog.clone(),
            flags: AcceptanceFlags {
                yes: pending.yes.then_some(true),
                accept_command: pending.accept_command.clone(),
            },
            session: pending.session,
            tty: pending.tty,
            answer: found.answer,
        },
        sha256,
    )
    .await
}

/// Where the install stopped: the plugin, its entry and what printed before.
pub struct Shown<'a> {
    /// The plugin.
    pub id: &'a str,
    /// Its catalog entry.
    pub entry: &'a CatalogPlugin,
    /// What printed before.
    pub before: &'a [String],
}

/// The run that ends the install at its command: the question, or the refusal. `None` when the command runs or the entry has none.
pub async fn stop_at_command(
    at: Shown<'_>,
    pending: &PendingInstall,
    found: &InstallFound,
    sha256: &dyn Sha256,
) -> Option<InstallRun> {
    let shown = displayed_of(at.id, at.entry)?;
    match acceptance_of(&shown, pending, found, sha256).await {
        CommandAcceptance::Run { .. } => None,
        CommandAcceptance::Ask { prompt, .. } => {
            let mut before = at.before.to_vec();
            before.push(shown.command.clone());
            Some(InstallRun::Ask { before, prompt })
        }
        CommandAcceptance::Line {
            line,
            shown_command,
            ..
        } => Some(not_run(
            &line,
            &shown_command,
            &NotRun {
                id: at.id,
                scope: pending.scope,
                before: at.before,
                command: &shown.command,
            },
        )),
    }
}
