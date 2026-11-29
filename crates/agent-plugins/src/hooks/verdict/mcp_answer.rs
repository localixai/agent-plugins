//! Ported from `src/hooks/verdict/mcp-answer.ts` at sha256:c3a0a573057f, held to its vectors.
//!
//! An `mcp_tool` hook's answer (hooks.md, "How the tool's result is read"; Agent Plugins Extended
//! §7.3.5 items 2–4, §7.4.3): the text is read as command-hook stdout; `isError: true`, a server
//! that was not connected and an answer the client could not read are failures, which `onFailure:
//! "block"` (2.1.328) turns into a block.

use super::debug_lines::Subject;
use super::exit2::exit2_rule;
use super::exited::interpret_exited;
use super::on_failure::{
    Failure, FailureCause, failure_verdict, on_failure_blocks, refused_verdict,
};
use super::stdout_kind::read_body;
use crate::hooks::handlers::context::ExitedRun;
use crate::js::{JsObject, JsValue, property_order};

/// The events where an unreadable answer refuses what the hook was checking, whatever `onFailure`
/// says.
const REFUSES_UNREADABLE: [&str; 1] = ["PreToolUse"];

/// The fields of a hook's JSON output (hooks.md, "JSON output"), `reason` excepted (J7.212).
const OUTPUT_FIELDS: [&str; 7] = [
    "continue",
    "stopReason",
    "suppressOutput",
    "systemMessage",
    "terminalSequence",
    "decision",
    "hookSpecificOutput",
];

/// J7.212: with `"block"` on an event that can block, "a non-empty answer also counts as a failure
/// unless it is `{}` or JSON that sets a hook output field other than `reason`".
fn answer_fails(subject: &Subject, text: &str) -> bool {
    if !on_failure_blocks(subject) || !exit2_rule(&subject.event).is_some_and(|rule| rule.can_block)
    {
        return false;
    }
    let body = read_body(text);
    if body.empty {
        return false;
    }
    let Some(JsValue::Object(json)) = body.json else {
        return true;
    };
    let keys = property_order(&json);
    !keys.is_empty()
        && !keys
            .iter()
            .any(|(key, _)| OUTPUT_FIELDS.contains(&key.as_str()))
}

fn tool_error(text: &str) -> Failure {
    Failure {
        cause: FailureCause::ToolError,
        text: text.to_owned(),
        detail: text.to_owned(),
    }
}

const NO_OUTPUT_FIELD: &str = "the answer is not empty, not {} and sets no hook output field, which counts as a failure under onFailure \"block\"";

/// The verdict of an `mcp_tool` hook's answer; `unreadable` is why the client could not read it.
pub fn interpret_mcp(
    subject: &Subject,
    is_error: bool,
    text: String,
    unreadable: Option<&str>,
) -> JsObject {
    if unreadable.is_some() {
        return if REFUSES_UNREADABLE.contains(&subject.event.as_str()) {
            refused_verdict(subject, &tool_error(&text))
        } else {
            failure_verdict(subject, &tool_error(&text))
        };
    }
    if is_error {
        return failure_verdict(subject, &tool_error(&text));
    }
    if answer_fails(subject, &text) {
        return failure_verdict(
            subject,
            &Failure {
                cause: FailureCause::InvalidOutput,
                text: NO_OUTPUT_FIELD.to_owned(),
                detail: text,
            },
        );
    }
    let exited = ExitedRun {
        exit_code: 0,
        stdout: text,
        stderr: String::new(),
        output_held_open: None,
    };
    interpret_exited(subject, &exited)
}
