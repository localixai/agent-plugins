//! Ported from `src/cli/install-success.ts` at sha256:65f8dc172c7b, held to its vectors.
//!
//! The success lines of `claude plugin install`.

use serde::Deserialize;

use super::install_config::{ConfigOutcome, InstallOptions, not_applied_lines, not_yet_set_line};
use super::update_dependencies::dependency_list;
use crate::marketplace::dependency_install_plan::InstallStep;
use crate::marketplace::install_scopes::InstallScope;

/// What a successful `claude plugin install` reports on.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Succeeded {
    /// The plugin.
    pub id: String,
    /// Its scope.
    pub scope: InstallScope,
    /// The dependencies installed with it.
    pub steps: Vec<InstallStep>,
    /// What `--config` gave.
    pub config: ConfigOutcome,
    /// The plugin's `userConfig` and its bundled servers'.
    pub options: InstallOptions,
    /// The dependencies left to the user.
    pub left_out: Vec<String>,
    /// The `engines` note of a local-folder plugin outside its range (§2.4); empty otherwise.
    pub engine_note: String,
}

/// The success lines: the install, what `--config` did not apply, the options still unset, dependencies left to the user.
#[must_use]
pub fn success_lines(done: Succeeded) -> String {
    let unset = not_yet_set_line(&done.id, &done.config);
    std::iter::once(format!(
        "Successfully installed plugin: {} (scope: {}){}{}",
        done.id,
        done.scope.as_str(),
        done.engine_note,
        dependency_list(&done.steps)
    ))
    .chain(not_applied_lines(&done.config, &done.options))
    .chain(unset)
    .chain(done.left_out)
    .collect::<Vec<_>>()
    .join("\n")
}

crate::registry::exports! {
    "cli/install-success" {
        "successLines" => ok |done: Succeeded| success_lines(done);
    }
}
