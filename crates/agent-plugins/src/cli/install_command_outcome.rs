//! Ported from `src/cli/install-command-outcome.ts` at sha256:f504498a4822, held to its vectors.
//!
//! The end of `claude plugin install` for a plugin whose marketplace entry installs it by running
//! a command (spec §15.6.6, §17.4.2), once the host ran it: `--json` carries `commandPrinted` and
//! `commandFailed` (§17.2.2, 2.1.330). A command that wrote to stderr on a successful install
//! turns the human line into a warning that shows what it wrote; a command that exited with an
//! error, was killed or timed out fails the install. The wording and the `command_failed` code are
//! the kit's (spec/judgments.md).

use serde::{Deserialize, Serialize};

use super::result::{CommandOutcome, CommandOutput, Extras, command_failed, command_succeeded};
use crate::js::{JsValue, trim_end};
use crate::marketplace::install_scopes::InstallScope;

/// What the host saw of the command's run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandSourceRan {
    /// What the command wrote to stderr; empty or absent when nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
    /// Why the command failed, when it exited with an error, was killed by a signal or timed out
    /// (the message of the issue `runCommandSource` returned). Absent when it succeeded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
}

/// What the install changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandInstallEffects {
    /// The plugin's id.
    pub id: String,
    /// The scope it installs into.
    pub scope: InstallScope,
}

/// The success `planInstall` returned for the plugin, before its command ran.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PlannedCommandInstall {
    /// What it prints.
    pub output: CommandOutput,
    /// What it changes.
    pub effects: CommandInstallEffects,
}

const fn succeeded(outcome: CommandOutcome) -> bool {
    match outcome {
        CommandOutcome::Ok => true,
        CommandOutcome::Failed => false,
    }
}

fn rest_of(message: &str) -> impl Iterator<Item = &str> {
    message.split('\n').skip(1)
}

/// The planned success with the two booleans, or the failure the command caused.
#[must_use]
pub fn conclude_command_install(
    planned: PlannedCommandInstall,
    ran: &CommandSourceRan,
) -> CommandOutput {
    let CommandOutput::Result { result } = &planned.output else {
        return planned.output;
    };
    if !succeeded(result.outcome) {
        return planned.output;
    }
    let CommandInstallEffects { id, scope } = &planned.effects;
    let fields = result.fields.clone().unwrap_or_default();
    let with = |printed: bool, failed: bool| {
        let mut fields = fields.clone();
        fields.insert("commandPrinted".to_owned(), JsValue::Bool(printed));
        fields.insert("commandFailed".to_owned(), JsValue::Bool(failed));
        Some(fields)
    };
    if let Some(failure) = &ran.failure {
        let message = format!("Failed to install plugin \"{id}\": {failure}");
        let extras = Extras {
            failure_code: Some("command_failed".to_owned()),
            fields: with(false, true),
        };
        return command_failed("install", &message, extras);
    }
    let printed = trim_end(ran.stderr.as_deref().unwrap_or(""));
    if printed.is_empty() {
        let extras = Extras {
            failure_code: None,
            fields: with(false, false),
        };
        return command_succeeded("install", &result.message, extras);
    }
    let head = format!(
        "Installed {id} (scope: {}) with a warning: its install command wrote to stderr:",
        scope.as_str()
    );
    let warning = [head.as_str(), printed]
        .into_iter()
        .chain(rest_of(&result.message))
        .collect::<Vec<_>>()
        .join("\n");
    command_succeeded(
        "install",
        &warning,
        Extras {
            failure_code: None,
            fields: with(true, false),
        },
    )
}

crate::registry::exports! {
    "cli/install-command-outcome" {
        "concludeCommandInstall" => ok |planned: PlannedCommandInstall, ran: CommandSourceRan| conclude_command_install(planned, &ran);
    }
}
