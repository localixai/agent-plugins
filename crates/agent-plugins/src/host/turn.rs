//! Ported from `src/host/turn.ts` at sha256:a67165fa355d, held to its vectors.
//!
//! What a turn may change over the session it runs in (docs/API.md, "Host and sessions", "Turns"):
//! the mode, effort, folders, shell answer and model limits of that turn, the prompt and agent the
//! hooks report, and whether it is interactive. Whatever a turn leaves out stays what the session
//! had.
//!
//! Judgment (spec/judgments.md): `sessionId`, `transcriptPath` and `trusted` are not here. They
//! name the session and its workspace trust, which a turn does not change; `interactive` is here
//! because the same session can serve a `-p` turn and an interactive one; `ports` is here because
//! a host binds the model evaluators, MCP caller and observer of the run it serves, and a session
//! outlives its runs (the turn's ports replace the session's whole). `locations` is not here: the
//! project folder is where the session started (hooks.md, "Worktrees are different"). A field
//! given as `undefined` is ignored, as in `HostUpdate`.
//!
//! The session's options are the host's, so the crate takes them as the object the host holds.

use crate::js::JsObject;

/// The members of the session's options a turn may give.
const TURN_FIELDS: [&str; 12] = [
    "permissionMode",
    "effort",
    "cwd",
    "additionalDirectories",
    "shellPermission",
    "promptId",
    "scratchpadDir",
    "agent",
    "folderTrustAccepted",
    "interactive",
    "limits",
    "ports",
];

/// The session's options with what the turn gives over them: a member the turn leaves out, or
/// gives as `undefined`, stays the session's.
#[must_use]
pub fn apply_turn(base: JsObject, turn: &JsObject) -> JsObject {
    let mut options = base;
    for (key, value) in turn {
        if TURN_FIELDS.contains(&key.as_str()) && !value.is_undefined() {
            options.insert(key.clone(), value.clone());
        }
    }
    options
}

crate::registry::exports! {
    "host/turn" {
        "applyTurn" => ok |base: JsObject, turn: JsObject| apply_turn(base, &turn);
    }
}
