//! Part of the port of `src/cli/uninstall-plan.ts`: the helpers that word and shape an uninstall's
//! conclusion.

use super::{
    AfterRemoval, Cleanup, Confirm, RemoveStart, UninstallConclusion, failed, failure_line,
};
use crate::cli::plugin_ref::name_of;
use crate::cli::result::ResultFields;
use crate::cli::uninstall_data::{
    Keeping, Remaining, Retention, RetentionFacts, uninstall_retention,
};
use crate::cli::uninstall_refusal::{StillSwitchedOn, still_on_reason};
use crate::js::JsValue;
use crate::marketplace::install_scopes::InstallScope;

pub(super) fn result_fields(start: &RemoveStart) -> ResultFields {
    [
        ("pluginId".to_owned(), JsValue::from(start.id.as_str())),
        ("scope".to_owned(), JsValue::from(start.scope.as_str())),
    ]
    .into_iter()
    .collect()
}

pub(super) fn still_on(start: &RemoveStart, fact: &StillSwitchedOn) -> UninstallConclusion {
    let name = name_of(&start.id);
    let reason = format!("\"{name}\" was not uninstalled: {}", still_on_reason(fact));
    let message = failure_line(&start.argument, &reason);
    UninstallConclusion {
        output: failed(&message, "settings_still_on", Some(result_fields(start))),
        json: start.json,
        remove_record: false,
        cleanup: Vec::new(),
        remove_pruned: Vec::new(),
    }
}

pub(super) fn cleanup_of(id: &str, retention: &Retention) -> Option<Cleanup> {
    let delete_saved = retention.saved == Keeping::Delete;
    let folder = (retention.data == Keeping::Delete).then(|| retention.data_folder.clone());
    if !delete_saved && folder.is_none() {
        return None;
    }
    Some(Cleanup {
        id: id.to_owned(),
        delete_saved,
        delete_data_folder: folder,
    })
}

/// The orphans to remove: those the user confirmed or `-y` allowed.
pub(super) fn pruned_of(start: &RemoveStart, after: &AfterRemoval) -> Vec<String> {
    if start.prune.confirm == Confirm::Ask && after.prune_confirmed != Some(true) {
        return Vec::new();
    }
    start.prune.orphans.clone()
}

pub(super) fn without_pruned(
    remaining: &Remaining,
    pruned: &[String],
    scope: InstallScope,
) -> Remaining {
    match remaining {
        Remaining::Records(records) => Remaining::Records(
            records
                .iter()
                .filter(|record| record.scope != scope || !pruned.contains(&record.id))
                .cloned()
                .collect(),
        ),
        Remaining::Unreadable(text) => Remaining::Unreadable(text.clone()),
    }
}

pub(super) const KEPT_NOTE: &str = "The options, secrets and data directory stayed because the installed plugins could not be read back and the plugin may still be installed at another scope";

pub(super) fn unreadable_note(retention: &Retention) -> String {
    format!(
        "{KEPT_NOTE}. To delete them, remove the saved options and secrets in /plugin or the settings, and the folder ~/.claude/plugins/data/{}/",
        retention.data_folder
    )
}

pub(super) fn required_note(required_by: &[String]) -> String {
    if required_by.is_empty() {
        String::new()
    } else {
        format!(" — warning: required by {}", required_by.join(", "))
    }
}

pub(super) fn success_message(start: &RemoveStart, extra: Vec<String>) -> String {
    std::iter::once(format!(
        "Successfully uninstalled plugin: {} (scope: {}){}",
        name_of(&start.id),
        start.scope.as_str(),
        required_note(&start.required_by)
    ))
    .chain(extra)
    .collect::<Vec<_>>()
    .join("\n")
}

pub(super) fn json_fields(start: &RemoveStart, retention: &Retention) -> ResultFields {
    let mut fields = result_fields(start);
    fields.insert(
        "keptData".to_owned(),
        JsValue::Bool(retention.data == Keeping::Keep),
    );
    if let Some(saved_kept) = retention.saved_kept {
        fields.insert("savedKept".to_owned(), JsValue::from(saved_kept));
    }
    fields
}

pub(super) fn retention_of(id: &str, start: &RemoveStart, remaining: &Remaining) -> Retention {
    uninstall_retention(&RetentionFacts {
        id: id.to_owned(),
        scope: start.scope,
        keep_data: Some(start.keep_data),
        remaining: remaining.clone(),
        case_insensitive_file_system: None,
        bundles: None,
    })
}
