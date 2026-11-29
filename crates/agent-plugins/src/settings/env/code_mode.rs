//! Ported from `src/settings/env/code-mode.ts` at sha256:ffabc7bbdcb4, held to its vectors.
//!
//! Where `CLAUDE_CODE_EXPERIMENTAL_CODE_MODE` takes effect (spec §12.7.4 item 3): "turns Code Mode
//! on only from the launch environment, user settings or `--settings`, never from managed, project
//! or local settings; a `0` in any of those three or in managed settings keeps Code Mode off
//! whatever the others say, and under a managed `1` a `1` in the launch environment is ignored, so
//! the user's own `1` goes in user settings." Project and local values never reach here: the
//! repository drops them (`ignoredBecause`, reason `code-mode`). Judgment (spec/judgments.md): `1`
//! turns it on and `0` off; any other value is neither.

use serde::{Deserialize, Serialize};

/// The variable's value in each place that may set it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeModeValues {
    /// The launch environment's value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<String>,
    /// The `env` value of user settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// The `env` value of `--settings`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag: Option<String>,
    /// The `env` value of managed settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed: Option<String>,
}

/// Whether Code Mode is on.
#[must_use]
pub fn code_mode_on(values: &CodeModeValues) -> bool {
    let is = |value: &Option<String>, text: &str| value.as_deref() == Some(text);
    let CodeModeValues {
        launch,
        user,
        flag,
        managed,
    } = values;
    if [launch, user, flag, managed]
        .into_iter()
        .any(|value| is(value, "0"))
    {
        return false;
    }
    let launch_counts = is(launch, "1") && !is(managed, "1");
    is(user, "1") || is(flag, "1") || launch_counts
}

crate::registry::exports! {
    "settings/env/code-mode" {
        "codeModeOn" => ok |values: CodeModeValues| code_mode_on(&values);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(text: &str) -> String {
        text.to_owned()
    }

    #[test]
    fn a_managed_one_ignores_the_launch_one() {
        let launch = CodeModeValues {
            launch: Some(set("1")),
            ..CodeModeValues::default()
        };
        assert!(code_mode_on(&launch));
        assert!(!code_mode_on(&CodeModeValues {
            managed: Some(set("1")),
            ..launch.clone()
        }));
        assert!(!code_mode_on(&CodeModeValues {
            user: Some(set("1")),
            flag: Some(set("0")),
            ..launch
        }));
    }
}
