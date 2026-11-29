//! Ported from `src/cli/install-plan.ts` at sha256:93d5f4caf465, held to its vectors.
//!
//! The second half of `claude plugin install <plugin>` (plugins/cli-reference.md, "plugin install",
//! "Accept a displayed install command"): the decision ladder once the host has added the
//! `--marketplace` source and refreshed. In order: the plugin is looked up (`Plugin "<name>" not found
//! in any configured marketplace` for a bare name nobody lists); one already installed at that scope
//! ends with `Plugin "<id>" is already installed (scope: <scope>)` and exit `0`, still planning any
//! missing dependency ("re-running `claude plugin install` on the dependent"); the `--config` values
//! are checked; the dependency closure is planned; a command-source or `headersHelper` entry prints its
//! command and needs `-y` or the digest (`decideAcceptance`). The refusals the docs do not quote are in
//! spec/judgments.md.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::configure_plan::SavedValues;
use super::install_command_step::{Shown, stop_at_command};
use super::install_config::{ConfigOutcome, InstallOptions, apply_config};
use super::install_engines::{InstallEngineCheck, InstallEngineFacts, install_engine_check};
use super::install_lookup::{Located, before_lines, locate, marketplace_refusal};
use super::install_refusals::{closure_refusal, config_refusal, invalid_entry_refusal};
use super::install_start::PendingInstall;
use super::install_success::{Succeeded, success_lines};
use super::records_refusal::records_refusal;
use super::result::{CommandOutput, Extras, ResultFields, command_succeeded};
use crate::format::marketplace::entry_display::{WithInvalid, invalid_entry_message};
use crate::format::marketplace::marketplace_names::RegisteredMarketplace;
use crate::js::{JsObject, JsValue};
use crate::marketplace::dependency_graph::{CatalogPlugin, GraphFacts};
use crate::marketplace::dependency_install_plan::{InstallRequest, InstallStep, install_closure};
use crate::marketplace::install_messages::RefusingCommand;
use crate::marketplace::install_scopes::InstallScope;
use crate::ports::marketplace::Sha256;

/// The marketplace `--marketplace` added or reused. `registered` is the fetch's fact for the
/// download-folder rule: "A new one is added under the same organization policy checks as `claude
/// plugin marketplace add`", so a name that command refuses refuses the install.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddedMarketplace {
    /// Its name.
    pub name: String,
    /// It was added before.
    pub already_known: bool,
    /// The marketplaces registered.
    pub registered: Vec<RegisteredMarketplace>,
    /// When `alreadyKnown`: the source it was added from; another source fails (§17.20.2).
    #[serde(default)]
    pub existing_source: Option<JsValue>,
}

/// What the host found after its `--marketplace` add and refresh.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallFound {
    /// The installed plugins and the marketplace catalogs, after the refresh.
    pub graph: GraphFacts,
    /// The catalog text the run read, after its own refresh: it goes into the digest `--accept-command` names.
    pub catalog: String,
    /// The plugin's `userConfig` and its bundled servers'.
    pub options: InstallOptions,
    /// The marketplace `--marketplace` added or reused.
    #[serde(default)]
    pub added_marketplace: Option<AddedMarketplace>,
    /// The refresh the plan asked for failed: "the install proceeds from the cached catalog".
    #[serde(default)]
    pub refresh_failed: Option<bool>,
    /// The installed copy's directory exists; `false` for a record whose directory is gone ("not cached"), which a reinstall restores.
    #[serde(default)]
    pub installed_copy_present: Option<bool>,
    /// The answer to `Run this command now? [y/N]`, once the host has asked.
    #[serde(default)]
    pub answer: Option<bool>,
    /// The text `readInstalledPlugins` reported for a record of `installed_plugins.json` this version
    /// cannot read, or a format it does not know; the command then refuses (§16.6.2 item 1).
    #[serde(default)]
    pub unreadable_records: Option<String>,
    /// The `engines` of the version to install and the running client's version (spec §2.4): absent,
    /// the range is not checked.
    #[serde(default)]
    pub engines: Option<InstallEngineFacts>,
}

/// What the host carries out for a successful install.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InstallEffects {
    /// The plugin.
    pub id: String,
    /// Its scope.
    pub scope: InstallScope,
    /// Dependencies first; the plugin itself is installed after them unless it is already installed.
    pub steps: Vec<InstallStep>,
    /// Install the plugin (not for one that was already installed).
    pub install: bool,
    /// Write `enabledPlugins[<id>]: true` at the scope: not for one already installed, nor for one
    /// whose `defaultEnabled` is `false`, which "is installed but stays off until you turn it on"
    /// (install.md, "Choose an install scope"). Every step is enabled whatever its own default.
    pub enable: bool,
    /// The plugin's own values.
    pub config: SavedValues,
    /// Values for each bundled server, by server name.
    pub servers: IndexMap<String, JsObject>,
}

/// What the host does next.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum InstallRun {
    /// The host prints `before`, asks `prompt` and calls `planInstall` again with the answer.
    Ask {
        /// What prints first.
        before: Vec<String>,
        /// The question.
        prompt: String,
    },
    /// The plan `needs` catalog plugins fetched (`InstallPlan.needs`): the host fills them in `graph` and calls `planInstall` again.
    Needs {
        /// What prints first.
        before: Vec<String>,
        /// The plugins to fetch.
        needs: Vec<String>,
    },
    /// The command ends.
    Ended {
        /// What prints first.
        before: Vec<String>,
        /// What it prints.
        output: CommandOutput,
        /// What the host carries out.
        #[serde(skip_serializing_if = "Option::is_none")]
        effects: Option<Box<InstallEffects>>,
    },
}

const fn ended(output: CommandOutput, before: Vec<String>) -> InstallRun {
    InstallRun::Ended {
        before,
        output,
        effects: None,
    }
}

fn fields_of(id: &str, scope: InstallScope) -> ResultFields {
    [
        ("pluginId".to_owned(), JsValue::from(id)),
        ("scope".to_owned(), JsValue::from(scope.as_str())),
    ]
    .into_iter()
    .collect()
}

fn already_installed(
    id: &str,
    pending: &PendingInstall,
    found: &InstallFound,
    before: Vec<String>,
) -> Result<InstallRun, String> {
    let closure = install_closure(&request(id, pending.scope, "reinstall"), &found.graph)?;
    if !closure.needs.is_empty() {
        return Ok(InstallRun::Needs {
            before,
            needs: closure.needs,
        });
    }
    let message = format!(
        "Plugin \"{id}\" is already installed (scope: {})",
        pending.scope.as_str()
    );
    let output = command_succeeded(
        "install",
        &message,
        Extras {
            failure_code: None,
            fields: Some(fields_of(id, pending.scope)),
        },
    );
    if !closure.ok || closure.steps.is_empty() {
        return Ok(ended(output, before));
    }
    Ok(InstallRun::Ended {
        before,
        output,
        effects: Some(Box::new(InstallEffects {
            id: id.to_owned(),
            scope: pending.scope,
            steps: closure.steps,
            install: false,
            enable: false,
            config: SavedValues::default(),
            servers: IndexMap::new(),
        })),
    })
}

fn request(root: &str, scope: InstallScope, operation: &str) -> InstallRequest {
    InstallRequest {
        root: root.to_owned(),
        scope,
        operation: operation.to_owned(),
        host_version: None,
    }
}

fn is_installed_at(id: &str, scope: InstallScope, graph: &GraphFacts) -> bool {
    graph
        .installed
        .iter()
        .any(|record| record.id == id && record.scope == scope)
}

/// The entry's validity, the `engines` range and the `--config` values, checked before the closure.
fn checked_input(
    (id, entry): (&str, &CatalogPlugin),
    pending: &PendingInstall,
    found: &InstallFound,
) -> Result<(InstallEngineCheck, ConfigOutcome), Box<CommandOutput>> {
    let invalid = invalid_entry_message(&WithInvalid {
        invalid: entry.invalid.clone(),
    });
    if let Some(invalid) = invalid {
        return Err(Box::new(invalid_entry_refusal(&invalid)));
    }
    let engine = install_engine_check(id, found.engines.as_ref());
    if let Some(refusal) = engine.refusal {
        return Err(Box::new(refusal));
    }
    let config = apply_config(&pending.given, &found.options);
    if config.refused.is_empty() {
        Ok((engine, config))
    } else {
        Err(Box::new(config_refusal(&config)))
    }
}

/// What `claude plugin install` prints and does, once the host added the marketplace and refreshed.
///
/// # Errors
///
/// What the dependency closure throws for a range it cannot read.
pub async fn plan_install(
    pending: &PendingInstall,
    found: &InstallFound,
    sha256: &dyn Sha256,
) -> Result<InstallRun, String> {
    let before = before_lines(found);
    let records = records_refusal(
        RefusingCommand::Install,
        &pending.plugin,
        found.unreadable_records.as_deref(),
    );
    if let Some(records) = records {
        return Ok(ended(records, before));
    }
    if let Some(refused) = marketplace_refusal(pending, found) {
        return Ok(ended(refused, Vec::new()));
    }
    let (id, entry) = match locate(pending, found) {
        Located::Found { id, entry } => (id, *entry),
        Located::End { end } => return Ok(ended(*end, before)),
    };
    let scope = pending.scope;
    if is_installed_at(&id, scope, &found.graph) && found.installed_copy_present != Some(false) {
        return already_installed(&id, pending, found, before);
    }
    let entry = &entry;
    let (engine, config) = match checked_input((&id, entry), pending, found) {
        Ok(checked) => checked,
        Err(refusal) => return Ok(ended(*refusal, before)),
    };
    let closure = install_closure(&request(&id, scope, "install"), &found.graph)?;
    if !closure.needs.is_empty() {
        return Ok(InstallRun::Needs {
            before,
            needs: closure.needs,
        });
    }
    if !closure.ok {
        let messages: Vec<String> = closure
            .issues
            .into_iter()
            .map(|issue| issue.message)
            .collect();
        return Ok(ended(closure_refusal(&id, &messages), before));
    }
    let at = Shown {
        id: &id,
        entry,
        before: &before,
    };
    if let Some(stopped) = stop_at_command(at, pending, found, sha256).await {
        return Ok(stopped);
    }
    let left_out = closure
        .left_out
        .iter()
        .map(|one| one.message.clone())
        .collect();
    let lines = success_lines(Succeeded {
        id: id.clone(),
        scope,
        steps: closure.steps.clone(),
        config: config.clone(),
        options: found.options.clone(),
        left_out,
        engine_note: engine.suffix,
    });
    Ok(InstallRun::Ended {
        before,
        output: command_succeeded(
            "install",
            &lines,
            Extras {
                failure_code: None,
                fields: Some(fields_of(&id, scope)),
            },
        ),
        effects: Some(Box::new(InstallEffects {
            enable: entry.default_enabled != Some(false),
            id,
            scope,
            steps: closure.steps,
            install: true,
            config: config.plugin,
            servers: config.servers,
        })),
    })
}
