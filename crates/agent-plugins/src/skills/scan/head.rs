//! Ported from `src/skills/scan/head.ts` at sha256:87210c378788, held to its vectors.
//!
//! The skill or command without its body, field by field.

use crate::js::JsObject;

/// The skill or command without its body (a skill is the one with a `dir`; both lose `body`).
#[must_use]
pub fn head_of(mut invocable: JsObject) -> JsObject {
    invocable.shift_remove("body");
    invocable
}

crate::registry::exports! {
    "skills/scan/head" {
        "headOf" => ok |invocable: JsObject| head_of(invocable);
    }
}
