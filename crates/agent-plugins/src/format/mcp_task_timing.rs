//! Ported from `src/format/mcp-task-timing.ts` at sha256:c69097257506, held to its vectors.
//!
//! The `ttlMs` and `pollIntervalMs` an MCP server SHOULD send in a task answer and every
//! `tasks/get` response (mcp.md, "Choose a time to live and a poll interval"; §8.10): `ttlMs` is
//! how long the server keeps the task from its creation, its longest run time plus the time it
//! keeps the result (at least an hour, so a user who exits and resumes the session still gets it),
//! or `null` for no limit; `pollIntervalMs` is 10000 to 30000 for a job longer than a minute and
//! 2000 for a shorter one. For a plugin author's server or its tests; the client polls as the
//! server says.

use serde::{Deserialize, Serialize};

use crate::js::{JsValue, math_max};

/// "At least an hour": how long a finished task's result is kept by default.
pub const MCP_TASK_MIN_RESULT_KEEP_MS: f64 = 60.0 * 60.0 * 1000.0;

const MINUTE_MS: f64 = 60.0 * 1000.0;
const LONG_JOB_POLL: PollInterval = PollInterval {
    min: 10_000.0,
    max: 30_000.0,
};
const SHORT_JOB_POLL: PollInterval = PollInterval {
    min: 2000.0,
    max: 2000.0,
};

/// The job a server answers for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTaskTimingInput {
    /// The longest the job runs, in milliseconds.
    pub longest_run_ms: f64,
    /// How long the result is kept after the job ends; at least an hour is what the docs advise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_result_ms: Option<f64>,
    /// The server keeps tasks with no limit: `ttlMs` is `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlimited: Option<bool>,
}

/// An interval range.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PollInterval {
    /// The shortest interval.
    pub min: f64,
    /// The longest interval.
    pub max: f64,
}

/// What to send.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTaskTiming {
    /// The time to live, `null` for no limit.
    pub ttl_ms: JsValue,
    /// The interval range to send: one value inside it.
    pub poll_interval_ms: PollInterval,
}

/// What a server SHOULD send for a job: a 30-minute job kept one hour has `ttlMs` 5400000.
#[must_use]
pub fn recommended_mcp_task_timing(input: &McpTaskTimingInput) -> McpTaskTiming {
    let keep = math_max(
        input.keep_result_ms.unwrap_or(MCP_TASK_MIN_RESULT_KEEP_MS),
        MCP_TASK_MIN_RESULT_KEEP_MS,
    );
    McpTaskTiming {
        ttl_ms: if input.unlimited == Some(true) {
            JsValue::Null
        } else {
            JsValue::Number(input.longest_run_ms + keep)
        },
        poll_interval_ms: if input.longest_run_ms > MINUTE_MS {
            LONG_JOB_POLL
        } else {
            SHORT_JOB_POLL
        },
    }
}

crate::registry::exports! {
    "format/mcp-task-timing" {
        "MCP_TASK_MIN_RESULT_KEEP_MS" => ok || MCP_TASK_MIN_RESULT_KEEP_MS;
        "recommendedMcpTaskTiming" => ok |input: McpTaskTimingInput| recommended_mcp_task_timing(&input);
    }
}
