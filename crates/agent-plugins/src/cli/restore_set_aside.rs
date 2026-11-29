//! Ported from `src/cli/restore-set-aside.ts` at sha256:f02452843f6b, held to its vectors.
//!
//! `claude plugin restore-set-aside <plugin>@<marketplace> [--discard]` as a plan (spec
//! §17.10.1): when managed settings replaced a marketplace the user added, the client set aside
//! the `userConfig` options and secrets saved under that marketplace's ids; this command restores
//! them under the id, or deletes them with `--discard`. Only the full id the `claude plugin list`
//! note gives is matched, so a bare name never has anything set aside. Pure: the host knows which
//! ids hold set-aside values and carries out `action`.

use serde::{Deserialize, Serialize};

use super::result::{CommandOutput, Extras, command_succeeded, usage_error};
use crate::js::JsObject;

/// The command's arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSetAsideArguments {
    /// The full `name@marketplace` id.
    pub plugin: String,
    /// `--discard`: delete the set-aside values instead of restoring them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discard: Option<bool>,
    /// `--json`, which the command does not take (Judgment J17.34).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json: Option<bool>,
}

/// What the host knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSetAsideFacts {
    /// The ids that hold set-aside options or secrets.
    pub set_aside: Vec<String>,
}

/// Restore or discard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SetAsideKind {
    /// `restore`.
    Restore,
    /// `discard`.
    Discard,
}

/// What the host does with the set-aside values of `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetAsideAction {
    /// What to do.
    pub kind: SetAsideKind,
    /// The id.
    pub id: String,
}

/// The plan.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RestoreSetAsidePlan {
    /// What the command prints.
    pub output: CommandOutput,
    /// Absent when nothing changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<SetAsideAction>,
}

fn lines(kind: SetAsideKind, id: &str) -> String {
    match kind {
        SetAsideKind::Restore => format!("Restored the options and secrets set aside for {id}."),
        SetAsideKind::Discard => format!("Discarded the options and secrets set aside for {id}."),
    }
}

/// The plan of one `restore-set-aside`.
#[must_use]
pub fn plan_restore_set_aside(
    args: &RestoreSetAsideArguments,
    facts: &RestoreSetAsideFacts,
) -> RestoreSetAsidePlan {
    if args.json == Some(true) {
        return RestoreSetAsidePlan {
            output: usage_error("error: unknown option '--json'"),
            action: None,
        };
    }
    if !facts.set_aside.contains(&args.plugin) {
        let message = format!("No options or secrets are set aside for {}.", args.plugin);
        return RestoreSetAsidePlan {
            output: command_succeeded("restore-set-aside", &message, Extras::default()),
            action: None,
        };
    }
    let action = SetAsideAction {
        kind: if args.discard == Some(true) {
            SetAsideKind::Discard
        } else {
            SetAsideKind::Restore
        },
        id: args.plugin.clone(),
    };
    let line = lines(action.kind, &action.id);
    RestoreSetAsidePlan {
        output: command_succeeded("restore-set-aside", &line, Extras::default()),
        action: Some(action),
    }
}

/// The values an id holds after a restore: a value it already holds for an option is kept and
/// the set-aside one dropped, which §17.10.1 item 1 allows.
#[must_use]
pub fn restored_values(current: JsObject, set_aside: JsObject) -> JsObject {
    let mut values = set_aside;
    values.extend(current);
    values
}

crate::registry::exports! {
    "cli/restore-set-aside" {
        "planRestoreSetAside" => ok |args: RestoreSetAsideArguments, facts: RestoreSetAsideFacts| plan_restore_set_aside(&args, &facts);
        "restoredValues" => ok |current: JsObject, set_aside: JsObject| restored_values(current, set_aside);
    }
}
