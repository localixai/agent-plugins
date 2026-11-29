//! Ported from `src/rules/target/input.ts` at sha256:89555c9370c3, held to its vectors.

use crate::js::JsValue;

/// The input fields the target matchers read: the SDK's own field names, so a rename in `AgentInput`,
/// `WebFetchInput` or `ArtifactInput` stops compiling here (E2). `skill` is the one the SDK has no
/// input type for (permissions.md, "Match by input parameter": `Skill(skill:<name>)`). In the crate
/// a field is its name.
pub type TargetField = str;

/// A string field of a tool's input, or `undefined` when the input has no such string.
#[must_use]
pub fn input_string<'a>(input: &'a JsValue, field: &TargetField) -> Option<&'a str> {
    input.as_object()?.get(field)?.as_str()
}

crate::registry::exports! {
    "rules/target/input" {
        "inputString" => ok |input: JsValue, field: String| input_string(&input, &field).map(str::to_owned);
    }
}
