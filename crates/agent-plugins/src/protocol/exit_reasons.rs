//! Ported from `src/protocol/exit-reasons.ts` at sha256:0ced782dca07, held to its vectors.
//!
//! Why a session ends (mods reference.md, "Session": `e.reason` of `session.end`; `/branch` reports
//! `resume`), tied to the official `ExitReason` union: an SDK update that adds or drops a reason
//! fails the typecheck of the npm package.

/// Why a session ends (mods reference.md, "Session": `e.reason` of `session.end`; `/branch`
/// reports `resume`), tied to the official `ExitReason` union.
pub const SESSION_END_REASONS: [&str; 5] =
    ["clear", "resume", "logout", "prompt_input_exit", "other"];

crate::registry::exports! {
    "protocol/exit-reasons" {
        "SESSION_END_REASONS" => ok || SESSION_END_REASONS;
    }
}
