//! Ported from `src/protocol/is-record.ts` at sha256:479eb63580cc, held to its vectors.
//! A plain JSON-style object: not `null`, not an array. The one guard every reader of parsed JSON,
//! YAML or a value from the host uses before it reads keys.

use crate::js::JsValue;

/// Whether `value` is an object, the only value that has keys to read.
#[must_use]
pub fn is_record(value: &JsValue) -> bool {
    value.is_object()
}

crate::registry::exports! {
    "protocol/is-record" {
        "isRecord" => ok |value: JsValue| is_record(&value);
    }
}
