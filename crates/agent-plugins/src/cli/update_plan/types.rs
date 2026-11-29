//! Part of the port of `src/cli/update-plan.ts`: its types and the helpers that shape a result.

use crate::cli::result::{CommandOutput, Extras, ResultFields, command_failed, command_succeeded};
use crate::js::JsValue;
use crate::marketplace::dependency_graph::GraphFacts;
use crate::marketplace::dependency_install_plan::InstallStep;
use crate::marketplace::install_scopes::InstallScope;
use serde::{Deserialize, Serialize};

/// The command line.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateArguments {
    /// `name` or `name@marketplace`.
    pub plugin: String,
    /// `--scope`.
    #[serde(default)]
    pub scope: Option<String>,
    /// `-y`.
    #[serde(default)]
    pub yes: Option<bool>,
    /// `--accept-command`.
    #[serde(default)]
    pub accept_command: Option<String>,
}

/// What the host read, but the environment (its own port).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFacts {
    /// The plugins installed for the current project, at every scope.
    pub installs: Vec<JsValue>,
    /// The catalog's text, for the digest.
    pub catalog: String,
    /// The run is an interactive session.
    pub session: bool,
    /// Both stdin and stdout are a terminal.
    pub tty: bool,
    /// The answer to the prompt, on the second call.
    #[serde(default)]
    pub answer: Option<bool>,
    /// The install records could not be read: why.
    #[serde(default)]
    pub unreadable_records: Option<String>,
    /// The installed plugins and the catalogs after the refresh: the update installs the declared
    /// dependencies the plugin is missing (§16.24.1 item 4). Absent, it plans none.
    #[serde(default)]
    pub graph: Option<GraphFacts>,
}

/// What the host carries out for an update that found a newer version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UpdateEffects {
    /// The plugin.
    pub id: String,
    /// Its scope.
    pub scope: InstallScope,
    /// The version it is updated to.
    pub to: String,
    /// The version it had.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

/// A retry of the dependency install in the cached copy: the host runs it and reports with `concludeRetry`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RetryRequest {
    /// The plugin.
    pub id: String,
    /// Its scope.
    pub scope: InstallScope,
    /// The plugin as typed.
    pub argument: String,
    /// The latest-version line.
    pub latest: String,
    /// The result's fields.
    pub fields: ResultFields,
    /// The missing dependencies the update installs with it (§16.24.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<Vec<InstallStep>>,
}

/// What the host does next.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum UpdateRun {
    /// The host prints `before`, asks `prompt` and calls again with the answer.
    Prompt {
        /// The lines first.
        before: Vec<String>,
        /// The question.
        prompt: String,
    },
    /// The host retries the dependency install.
    Retry {
        /// The lines first.
        before: Vec<String>,
        /// The retry.
        retry: RetryRequest,
    },
    /// The dependency plan `needs` catalog plugins fetched: the host fills them in `graph` and calls again.
    Needs {
        /// The lines first.
        before: Vec<String>,
        /// The catalog plugins to fetch.
        needs: Vec<String>,
    },
    /// The result.
    Ended {
        /// The lines first.
        before: Vec<String>,
        /// What it prints.
        output: CommandOutput,
        /// The update to carry out.
        #[serde(skip_serializing_if = "Option::is_none")]
        update: Option<UpdateEffects>,
        /// The missing dependencies to install with the update, dependencies first (§16.24.1 item 4).
        #[serde(skip_serializing_if = "Option::is_none")]
        dependencies: Option<Vec<InstallStep>>,
    },
}

/// How the host's retry went.
#[derive(Clone, Debug, Deserialize)]
pub struct RetryOutcome {
    /// It succeeded.
    pub ok: bool,
    /// Why it failed.
    #[serde(default)]
    pub reason: Option<String>,
}

pub(super) const fn ended(output: CommandOutput, before: Vec<String>) -> UpdateRun {
    UpdateRun::Ended {
        before,
        output,
        update: None,
        dependencies: None,
    }
}

/// `ended(...)` with the dependencies to install spread in (`...installing`).
pub(super) fn ended_installing(
    output: CommandOutput,
    before: Vec<String>,
    dependencies: Option<Vec<InstallStep>>,
) -> UpdateRun {
    UpdateRun::Ended {
        before,
        output,
        update: None,
        dependencies,
    }
}

pub(super) fn checking(argument: &str) -> Vec<String> {
    vec![format!("Checking for updates for plugin \"{argument}\"…")]
}

pub(super) fn succeeded(message: &str, fields: ResultFields) -> CommandOutput {
    let extras = Extras {
        failure_code: None,
        fields: Some(fields),
    };
    command_succeeded("update", message, extras)
}

pub(super) fn failed(message: &str, code: &str, fields: ResultFields) -> CommandOutput {
    let extras = Extras {
        failure_code: Some(code.to_owned()),
        fields: Some(fields),
    };
    command_failed("update", message, extras)
}

pub(super) fn fields_of(id: &str, scope: InstallScope) -> ResultFields {
    [("pluginId", id.into()), ("scope", scope.as_str().into())]
        .into_iter()
        .map(|(key, value): (&str, JsValue)| (key.to_owned(), value))
        .collect()
}
