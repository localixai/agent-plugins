//! Part of the port of `src/hooks/verdict/exited.ts`: the verdict of each exit class.

use super::{
    Read, applied_output, base, invalid_output, line_for, missing_file, other_exit, success,
};
use crate::hooks::source_kind::{LabelledEntry, is_plugin_source, plugin_label};
use crate::hooks::verdict::debug_lines::Subject;
use crate::hooks::verdict::exit_codes::{ExitClass, MessageFrom, ResultKind};
use crate::hooks::verdict::exit2::StderrChannel;
use crate::hooks::verdict::notices::from_plugin;
use crate::hooks::verdict::on_failure::{failure_verdict, on_failure_blocks, value_of, with_block};
use crate::hooks::verdict::route::{BlockText, routed_block};
use crate::hooks::verdict::types::{BlockVia, Feedback, HookNotice};
use crate::js::{JsObject, JsValue, trim};
use serde::Deserialize as _;

pub(super) fn exit0(read: &Read<'_>) -> JsObject {
    if read.cell.result == ResultKind::NonBlockingError {
        failure_verdict(read.subject, &invalid_output(read))
    } else {
        success(read, ExitClass::Zero)
    }
}

/// Exit 2 on an event that cannot block: the stderr goes where the table's row says.
pub(super) fn unblockable(read: &Read<'_>) -> JsObject {
    let subject = read.subject;
    let message = line_for(subject, trim(&read.run.stderr));
    let handler_id = subject.entry_id();
    let mut verdict = base(subject);
    verdict.insert("status".to_owned(), JsValue::from("non-blocking-error"));
    verdict.insert("succeeded".to_owned(), JsValue::Bool(false));
    if let Some(output) = applied_output(read, ExitClass::Two) {
        verdict.insert("output".to_owned(), JsValue::Object(output));
    }
    match read.rule.stderr {
        StderrChannel::Claude => {
            let feedback = Feedback {
                handler_id,
                to: "claude".to_owned(),
                text: message,
            };
            verdict.insert("feedback".to_owned(), value_of(&feedback));
        }
        StderrChannel::User => {
            let notice = HookNotice {
                handler_id,
                message,
            };
            verdict.insert("notice".to_owned(), value_of(&notice));
        }
        StderrChannel::UserAndClaude | StderrChannel::Debug | StderrChannel::Discarded => {}
    }
    verdict
}

/// The plugin whose hook this is, when it is one: the error names it, the same way the missing
/// directory notice does (`pluginLabel`).
pub(super) fn plugin_of(subject: &Subject) -> Option<String> {
    let entry = LabelledEntry::deserialize(subject.entry.clone()).ok()?;
    if is_plugin_source(&entry.source) {
        plugin_label(&entry)
    } else {
        None
    }
}

/// "When a plugin's hook blocks this way and its stderr is the blocking message": a hook that
/// printed nothing to stderr has no message to end, so the sentence is left out.
pub(super) fn stderr_message(subject: &Subject, reason: &str) -> String {
    if reason.is_empty() {
        line_for(subject, reason)
    } else {
        from_plugin(&line_for(subject, reason), plugin_of(subject).as_deref())
    }
}

pub(super) fn blocked(read: &Read<'_>) -> JsObject {
    let subject = read.subject;
    let reason = trim(&read.run.stderr).to_owned();
    let block = routed_block(
        &subject.event,
        BlockVia::Exit2,
        BlockText {
            message: stderr_message(subject, &reason),
            reason,
        },
        read.rule
            .blocks_unless_directory_gone
            .then(|| "worktree-directory-remains".to_owned()),
    );
    let mut verdict = base(subject);
    verdict.insert("status".to_owned(), JsValue::from("blocked"));
    verdict.insert("succeeded".to_owned(), JsValue::Bool(false));
    let mut verdict = with_block(verdict, &subject.entry_id(), &block);
    if let Some(output) = applied_output(read, ExitClass::Two) {
        verdict.insert("output".to_owned(), JsValue::Object(output));
    }
    verdict
}

/// "Stop, SubagentStop, TaskCompleted, and a plugin's UserPromptSubmit hook: when your hook exits
/// 2 with nothing on stdout and its stderr says a file is missing, such as `No such file or
/// directory`, Claude Code treats the run as a non-blocking error."
pub(super) fn is_missing_file(read: &Read<'_>) -> bool {
    read.reading.text.is_empty()
        && missing_file(&read.run.stderr)
        && read.rule.missing_file_is_error.is_some_and(|is_error| {
            read.subject
                .source()
                .is_some_and(|source| is_error(&source))
        })
}

pub(super) fn exit2(read: &Read<'_>) -> JsObject {
    if is_missing_file(read) {
        return failure_verdict(read.subject, &other_exit(read));
    }
    if read
        .rule
        .cannot_block_when
        .is_some_and(|cannot| cannot(&read.subject.facts))
    {
        return unblockable(read);
    }
    if read.rule.can_block {
        blocked(read)
    } else {
        unblockable(read)
    }
}

/// A hook that fails when it exits with another code than 0 or 2 (a failure for `onFailure`,
/// too).
pub(super) fn exit_other(read: &Read<'_>) -> JsObject {
    let subject = read.subject;
    if read.rule.any_non_zero_blocks {
        return failure_verdict(subject, &other_exit(read));
    }
    if read.cell.result == ResultKind::NonBlockingError {
        let failure = if read.cell.message == MessageFrom::Validation {
            invalid_output(read)
        } else {
            other_exit(read)
        };
        return failure_verdict(subject, &failure);
    }
    // "Success. Claude Code ignores the exit code, and the fields alone decide. For hooks whose
    // failure blocks the action, the run counts as a failure instead."
    if on_failure_blocks(subject) {
        failure_verdict(subject, &other_exit(read))
    } else {
        success(read, ExitClass::Other)
    }
}
