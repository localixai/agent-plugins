//! Ported from `src/hooks/handlers/registry.ts` at sha256:f24742ac898a, held to its vectors.
//!
//! One runner per handler type (hooks.md, "Hook handler fields"): the TypeScript's table over the
//! official union is a `match` on the type here, so a type the SDK adds is a missed arm the
//! compiler does not see, and a hook of an unknown type is reported as not run.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::command::run_command::{CommandEntry, CommandRawRun, run_command};
use super::context::{BackgroundDone, RunContext};
use super::remote::agent::run_agent;
use super::remote::http::run_http;
use super::remote::mcp_tool::run_mcp_tool;
use super::remote::prompt::run_prompt;
use super::status::{StartedEntry, announce_start};
use super::timeouts::TimedEntry;
use crate::js::JsValue;
use crate::js::value::to_js_value;
use crate::ports::{BoxFuture, PortFailure};

/// What a handler's run is: one running in the background, whose process the core awaits, or any
/// other run as the TypeScript's `HandlerRun` spells it.
pub enum RunOf {
    /// It runs in the background.
    Background(BoxFuture<'static, BackgroundDone>),
    /// Any other run.
    Data(JsValue),
}

impl fmt::Debug for RunOf {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Background(_) => formatter.write_str("Background"),
            Self::Data(run) => formatter.debug_tuple("Data").field(run).finish(),
        }
    }
}

/// The raw run and the issues the run itself found (`HandlerResult`).
#[derive(Debug)]
pub struct HandlerRun {
    /// The run.
    pub run: RunOf,
    /// The issues.
    pub issues: Vec<JsValue>,
}

/// A run that did not happen, with why.
fn skipped(reason: String) -> HandlerRun {
    let run = JsValue::Object(
        [
            ("kind".to_owned(), JsValue::from("skipped")),
            ("reason".to_owned(), JsValue::from(reason)),
        ]
        .into_iter()
        .collect(),
    );
    HandlerRun {
        run: RunOf::Data(run),
        issues: Vec::new(),
    }
}

/// A run read back as data, with its issues.
fn handled<T: Serialize>(result: &T) -> HandlerRun {
    let value = to_js_value(result).unwrap_or_default();
    HandlerRun {
        run: RunOf::Data(value.get("run").cloned().unwrap_or_default()),
        issues: value
            .get("issues")
            .and_then(JsValue::as_array)
            .cloned()
            .unwrap_or_default(),
    }
}

/// A registered handler read by its type (`HandlerEntry<T>`): the part each runner reads.
#[derive(Debug)]
pub enum TypedEntry {
    /// A `command` handler.
    Command(Box<CommandEntry>),
    /// An `http` handler.
    Http(TimedEntry),
    /// An `mcp_tool` handler.
    McpTool(TimedEntry),
    /// A `prompt` handler.
    Prompt(TimedEntry),
    /// An `agent` handler.
    Agent(TimedEntry),
    /// A type no runner takes, by its name.
    Unknown(String),
}

/// The handler's type.
fn type_of(entry: &JsValue) -> String {
    entry
        .get("handler")
        .and_then(|handler| handler.get("type"))
        .map_or_else(|| "undefined".to_owned(), crate::js::string_of)
}

fn timed(entry: &JsValue) -> Result<TimedEntry, String> {
    TimedEntry::deserialize(entry.clone()).map_err(|error| error.to_string())
}

/// `entry` read by its handler's type.
///
/// # Errors
///
/// The entry is not one its type's runner reads.
pub fn typed_entry(entry: &JsValue) -> Result<TypedEntry, String> {
    let kind = type_of(entry);
    Ok(match kind.as_str() {
        "command" => TypedEntry::Command(Box::new(
            CommandEntry::deserialize(entry.clone()).map_err(|error| error.to_string())?,
        )),
        "http" => TypedEntry::Http(timed(entry)?),
        "mcp_tool" => TypedEntry::McpTool(timed(entry)?),
        "prompt" => TypedEntry::Prompt(timed(entry)?),
        "agent" => TypedEntry::Agent(timed(entry)?),
        _ => TypedEntry::Unknown(kind),
    })
}

/// Hands `entry` to the runner of its type.
///
/// # Errors
///
/// The failure of a command runner's port.
pub async fn run_of_type(
    entry: &TypedEntry,
    context: &RunContext<'_>,
) -> Result<HandlerRun, PortFailure> {
    Ok(match entry {
        TypedEntry::Command(entry) => {
            let result = run_command(entry, context).await?;
            let issues = to_js_value(&result.issues).unwrap_or_default();
            let issues = issues.as_array().cloned().unwrap_or_default();
            let run = match result.run {
                CommandRawRun::Background(background) => RunOf::Background(background.done),
                CommandRawRun::Foreground(run) => {
                    RunOf::Data(to_js_value(&run).unwrap_or_default())
                }
                CommandRawRun::Skipped(run) => RunOf::Data(to_js_value(&run).unwrap_or_default()),
            };
            HandlerRun { run, issues }
        }
        TypedEntry::Http(entry) => handled(&run_http(entry, context).await),
        TypedEntry::McpTool(entry) => handled(&run_mcp_tool(entry, context).await),
        TypedEntry::Prompt(entry) => handled(&run_prompt(entry, context).await),
        TypedEntry::Agent(entry) => handled(&run_agent(entry, context).await),
        TypedEntry::Unknown(kind) => skipped(format!("No runner takes a {kind} hook.")),
    })
}

/// Runs one handler: tells the host it started (`statusMessage`), then hands it to the runner of
/// its type. An entry its runner cannot read is a hook that could not start.
///
/// # Errors
///
/// The failure of the runner's port, which the run stage reads as a hook that could not run.
pub async fn run_handler(
    entry: &JsValue,
    context: &RunContext<'_>,
) -> Result<HandlerRun, PortFailure> {
    if let Ok(started) = StartedEntry::deserialize(entry.clone()) {
        announce_start(context.ports.observer.as_deref(), &started);
    }
    match typed_entry(entry) {
        Ok(typed) => run_of_type(&typed, context).await,
        Err(message) => Ok(HandlerRun {
            run: RunOf::Data(JsValue::Object(
                [
                    ("kind".to_owned(), JsValue::from("not-started")),
                    ("message".to_owned(), JsValue::from(message)),
                ]
                .into_iter()
                .collect(),
            )),
            issues: Vec::new(),
        }),
    }
}
