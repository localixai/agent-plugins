//! Ported from `src/cli/install-refusals.ts` at sha256:21000daa4eb4, held to its vectors.
//!
//! The refusals of `claude plugin install` before anything is written: bad `--config` values, a dependency closure that cannot be met.

use super::install_config::ConfigOutcome;
use super::result::{CommandOutput, Extras, command_failed};
use crate::js::{JsObject, JsValue};

/// The refusal of bad `--config` values.
#[must_use]
pub fn config_refusal(config: &ConfigOutcome) -> CommandOutput {
    let mut lines = vec!["Failed to install plugin:".to_owned()];
    lines.extend(
        config
            .refused
            .iter()
            .map(|problem| format!("--config {}: {}", problem.key, problem.message)),
    );
    let mut fields = JsObject::new();
    fields.insert(
        "invalidKeys".to_owned(),
        JsValue::Array(
            config
                .refused
                .iter()
                .map(|problem| JsValue::String(problem.key.clone()))
                .collect(),
        ),
    );
    command_failed(
        "install",
        &lines.join("\n"),
        Extras {
            failure_code: Some("invalid_config".to_owned()),
            fields: Some(fields),
        },
    )
}

/// The refusal of a dependency closure that cannot be met.
#[must_use]
pub fn closure_refusal(id: &str, messages: &[String]) -> CommandOutput {
    let mut lines = vec![format!("Failed to install plugin \"{id}\":")];
    lines.extend(messages.iter().cloned());
    command_failed(
        "install",
        &lines.join("\n"),
        Extras {
            failure_code: Some("dependency_error".to_owned()),
            fields: None,
        },
    )
}

/// An entry whose display field is malformed (spec §15.5.3): its message as the spec quotes it,
/// with `failureCode` `invalid_entry` (the code is the kit's, spec/judgments.md, J15.15).
#[must_use]
pub fn invalid_entry_refusal(message: &str) -> CommandOutput {
    command_failed(
        "install",
        message,
        Extras {
            failure_code: Some("invalid_entry".to_owned()),
            fields: None,
        },
    )
}

crate::registry::exports! {
    "cli/install-refusals" {
        "configRefusal" => ok |config: ConfigOutcome| config_refusal(&config);
        "closureRefusal" => ok |id: String, messages: Vec<String>| closure_refusal(&id, &messages);
        "invalidEntryRefusal" => ok |message: String| invalid_entry_refusal(&message);
    }
}
