//! Ported from `src/hooks/output/tool-output.ts` at sha256:58e742fb5408, held to its vectors.
//!
//! The output shape of the built-in tools a `PostToolUse` hook may replace (hooks.md, "PostToolUse
//! decision control"): "For built-in tools, a value that doesn't match the tool's output schema is
//! ignored and the original output is used. MCP tool output is passed through without schema
//! validation." Agent Plugins Extended J7.138: the shape is the tool's output type in the SDK's
//! `sdk-tools.d.ts`, where one is defined; a tool without one passes unchecked. The shapes are read
//! from that file (`tool_shapes/`, written by `scripts/tool-output-shapes.ts`), every nested field
//! included; a field the type does not declare is allowed, as the types are open.

use std::sync::LazyLock;

use serde::Serialize;

use super::tool_shape::{Shape, ShapeTable, read_table, shape_problem};
use super::tool_shapes::TOOL_SHAPES;
use crate::js::{JsObject, JsValue, property_order};

/// Code Mode's `REPL` tool, which the SDK types no output for (Agent Plugins Extended J7.214). The
/// client "accepts the copy only in this shape" (§7.6.11.3 item 2, code-mode.md "Redact code
/// output"): `code`, `stdout` and `stderr` strings, `error` a string or absent, `result` any value
/// or missing, `images` and `documents` lists (`[]` removes them).
const REPL_SHAPE: &str = r#"{
  "REPL": {
    "object": {
      "code": "string",
      "stdout": "string",
      "stderr": "string",
      "error?": "string",
      "result?": "unknown",
      "images?": {"array":"unknown"},
      "documents?": {"array":"unknown"}
    }
  }
}"#;

/// The shapes the spec states for tools the SDK gives no output type.
static SPEC_SHAPES: LazyLock<ShapeTable> = LazyLock::new(|| read_table(REPL_SHAPE));

fn shape_of(tool_name: &str) -> Option<&'static Shape> {
    TOOL_SHAPES
        .get(tool_name)
        .or_else(|| SPEC_SHAPES.get(tool_name))
}

/// The tools whose output shape the kit checks: every built-in tool the SDK gives an output type.
#[must_use]
pub fn checked_tool_outputs() -> Vec<String> {
    TOOL_SHAPES.keys().cloned().collect()
}

/// Fields of a tool's output a hook cannot change: `REPL`'s `refusedCalls`, which "Claude reads
/// unchanged" (code-mode.md, "Redact code output"), so an accepted copy carries the original's.
fn kept_fields(tool_name: &str) -> Option<&'static [&'static str]> {
    match tool_name {
        "REPL" => Some(&["refusedCalls"]),
        _ => None,
    }
}

/// `value` with the fields of `original` a hook cannot change put back.
#[must_use]
pub fn with_kept_fields(tool_name: &str, value: &JsValue, original: &JsValue) -> JsValue {
    let (Some(kept), JsValue::Object(members)) = (kept_fields(tool_name), value) else {
        return value.clone();
    };
    let mut fields: JsObject = property_order(members)
        .into_iter()
        .filter(|(key, _)| !kept.contains(&key.as_str()))
        .map(|(key, field)| (key.clone(), field.clone()))
        .collect();
    if let JsValue::Object(original) = original {
        for key in kept {
            if let Some(field) = original.get(*key) {
                fields.insert((*key).to_owned(), field.clone());
            }
        }
    }
    JsValue::Object(fields)
}

/// `mcp__<server>__<tool>`: "MCP tool output is passed through without schema validation".
#[must_use]
pub fn is_mcp_tool_name(name: &str) -> bool {
    name.starts_with("mcp__")
}

/// Whether a value may replace the tool's output; `message` says why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolOutputCheck {
    /// Whether it may.
    pub accepted: bool,
    /// The first place it breaks the tool's shape, when it may not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Whether `value` may replace the output of the built-in tool `tool_name`.
#[must_use]
pub fn check_tool_output(tool_name: &str, value: &JsValue) -> ToolOutputCheck {
    let Some(shape) = shape_of(tool_name) else {
        return ToolOutputCheck {
            accepted: true,
            message: None,
        };
    };
    let problem = shape_problem(shape, value, "");
    ToolOutputCheck {
        accepted: problem.is_none(),
        message: problem,
    }
}

crate::registry::exports! {
    "hooks/output/tool-output" {
        "CHECKED_TOOL_OUTPUTS" => ok checked_tool_outputs;
        "withKeptFields" => nullable |tool_name: String, value: JsValue, original: JsValue| with_kept_fields(&tool_name, &value, &original);
        "isMcpToolName" => ok |name: String| is_mcp_tool_name(&name);
        "checkToolOutput" => ok |tool_name: String, value: JsValue| check_tool_output(&tool_name, &value);
    }
}
