//! Ported from `src/host/session-skill-expand.ts` at sha256:b2e747a63c5f, held to its vectors.
//!
//! Expanding one of the session's skills (skills.md, "Inject dynamic context", "Run skills in a
//! subagent"): its body as its file holds it now, the session's facts the expansion reads (the shell
//! policy, the managed permission lock, the plugin-only hooks lock, the bare-repository check over
//! the host's folders) and `expandSkill`, in one call. The host gives the turn's ports with the
//! shell answer (`SessionOptions.shellPermission`, or the session's rules over its own facts,
//! `session_skill_permission`) and `commandEnvironment`, the session's subprocess environment
//! (`subprocessFor`).

mod facts;

#[cfg(feature = "conformance")]
use indexmap::IndexMap;
use serde::Deserialize;

use super::session_bare_repository::{Where, bare_repository_for};
use super::state::HostState;
use crate::agents::permission_baseline::PermissionMode;
use crate::js::Set;
use crate::skills::execution::{ShellAvailability, Trigger, TurnSession};
use crate::skills::expand::expand_skill;
use crate::skills::expand_policy::ExpandPolicy;
use crate::skills::expand_shell::{
    CommandEnvironment, ExpandPorts, ExpandRequest, RequestContext, Source,
};
use facts::{managed_permission_rules_only, read, shell_disabled, skill_session};

use crate::format::issues::error;
use crate::format::skill_types::BodyReader;
use crate::js::value::to_js_value;
use crate::js::{JsObject, JsValue};
use crate::ports::folder_scan::FolderScan;
use crate::ports::{PortFailure, Signal};

/// Whose invocation policy a trigger is checked against. Judgment (spec/judgments.md): a workflow's
/// agent calls the Skill tool, so it is the model's.
#[cfg(feature = "conformance")]
const INVOKER_OF: [(&str, &str); 4] = [
    ("user", "user"),
    ("model", "model"),
    ("scheduled-task", "scheduled-task"),
    ("workflow-agent", "model"),
];

/// An entry as the content reads it: its head, its place and its reader.
#[derive(Clone, Debug)]
pub struct ContentEntry {
    /// The skill or command without its body.
    pub invocable: JsObject,
    /// Reads its body.
    pub read_body: BodyReader,
    /// The `SKILL.md` or the command file, absolute.
    pub file: Option<String>,
    /// The skill's folder, absolute.
    pub directory: Option<String>,
}

/// An expansion that failed: also what a read of a skill's content returns when it fails.
#[must_use]
pub fn failed(name: &str, message: &str) -> JsValue {
    let issue = to_js_value(&error(&format!("/{name}"), message)).unwrap_or_default();
    let mut failure = JsObject::new();
    failure.insert("ok".to_owned(), JsValue::Bool(false));
    failure.insert("issues".to_owned(), JsValue::Array(vec![issue]));
    JsValue::Object(failure)
}

fn command_of(entry: &ContentEntry) -> &str {
    entry
        .invocable
        .get("command")
        .and_then(JsValue::as_str)
        .unwrap_or_default()
}

/// The body as the skill's file holds it now, or the skill's failure: gone, or refused by the
/// host's port (`The skill file cannot be read: …`).
async fn body_of(entry: &ContentEntry, signal: Option<&Signal>) -> Result<String, JsValue> {
    let command = command_of(entry);
    match entry.read_body.read(signal).await {
        Ok(Some(body)) => Ok(body),
        Ok(None) => Err(failed(
            command,
            "The skill file is gone or no longer loads as a skill",
        )),
        Err(cause) => Err(failed(
            command,
            &format!("The skill file cannot be read: {}", cause.message),
        )),
    }
}

/// The head with its place as the entry holds it, absolute: `${CLAUDE_SKILL_DIR}` is the row's
/// `directory`, computed once when the entries were built.
fn located_of(entry: &ContentEntry) -> JsObject {
    let mut located = entry.invocable.clone();
    if let Some(file) = &entry.file {
        located.insert("path".to_owned(), file.as_str().into());
    }
    if let Some(directory) = &entry.directory
        && located.contains_key("dir")
    {
        located.insert("dir".to_owned(), directory.as_str().into());
    }
    located
}

/// The skill with its body as the file holds it now and its absolute place, or the failure.
///
/// # Errors
///
/// The failure (`{ ok: false, issues }`) when the body cannot be read.
pub async fn content_of(
    entry: &ContentEntry,
    signal: Option<&Signal>,
) -> Result<JsObject, JsValue> {
    let body = body_of(entry, signal).await?;
    let mut content = located_of(entry);
    content.insert("body".to_owned(), body.into());
    Ok(content)
}

/// What the caller asked of the expansion (`ExpandOptions` without its signal).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpandAsked {
    /// What follows the name: `$ARGUMENTS`, `$0`, `$name`. Default none.
    #[serde(default)]
    pub arguments: Option<String>,
    /// Who fires the skill; default `user`.
    #[serde(default)]
    pub invoker: Option<Trigger>,
    /// The commands of the forked skills still running.
    #[serde(default)]
    pub running_forks: Option<Set<String>>,
    /// The longest a command's output may be.
    #[serde(default)]
    pub bash_output_max_chars: Option<f64>,
    /// `--bare`.
    #[serde(default)]
    pub bare: Option<bool>,
    /// The closest repository looks bare; absent, the session reads it through its folders.
    #[serde(default)]
    pub bare_repository: Option<bool>,
}

/// The turn's facts the expansion reads (`SessionOptions` with the live `cwd`).
#[derive(Clone)]
pub struct TurnFacts {
    /// `${CLAUDE_SESSION_ID}`.
    pub session_id: String,
    /// The session effort `${CLAUDE_EFFORT}` falls back to.
    pub effort: Option<String>,
    /// The model limits of the turn.
    pub limits: Option<TurnSession>,
    /// The session's permission mode.
    pub permission_mode: Option<PermissionMode>,
    /// `SessionOptions.interactive`, default `true`.
    pub interactive: Option<bool>,
    /// The live working directory.
    pub cwd: String,
}

/// What the host gives one expansion: the turn's ports (`runner`, `locations`, `environment`,
/// `permissions`, `scratch`), the session's `commandEnvironment` and its folders.
#[derive(Clone)]
pub struct ExpansionHosts<'a> {
    /// The turn's ports.
    pub ports: ExpandPorts<'a>,
    /// The session's subprocess environment for the shell a command runs in.
    pub command_environment: CommandEnvironment,
    /// The host's folders, for the bare-repository check; absent, nothing is read.
    pub folders: Option<&'a dyn FolderScan>,
}

/// Why `expansionOf` rejects as a whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpandFailure {
    /// The skill's content does not read as a skill.
    Skill(String),
    /// A port failed where the TypeScript does not catch it (the command runner).
    Port(PortFailure),
}

/// The skill expanded for one invocation of the session's: `plugin` is the id of the plugin the
/// entry belongs to.
///
/// # Errors
///
/// The skill's content does not read as a skill, or a port failed (`ExpandFailure`).
pub async fn expansion_of(
    state: &HostState,
    entry: &ContentEntry,
    plugin: Option<&str>,
    given: (ExpandAsked, TurnFacts),
    hosts: ExpansionHosts<'_>,
    signal: Signal,
) -> Result<JsValue, ExpandFailure> {
    let content = match content_of(entry, Some(&signal)).await {
        Ok(content) => content,
        Err(failure) => return Ok(failure),
    };
    let (asked, turn) = given;
    let windows = state.options.windows.unwrap_or(false);
    let body = content
        .get("body")
        .and_then(JsValue::as_str)
        .unwrap_or_default();
    let at = Where {
        folders: hosts.folders,
        cwd: &turn.cwd,
        body,
    };
    let bare_repository = bare_repository_for(asked.bare_repository, &signal, at).await;
    let request = ExpandRequest {
        arguments: asked.arguments.unwrap_or_default(),
        session_id: turn.session_id,
        effort: turn.effort,
        limits: turn.limits,
        permission_mode: turn.permission_mode,
        disable_shell_execution: shell_disabled(state),
        shells: read::<ShellAvailability>(&state.options.shells).unwrap_or(ShellAvailability {
            bash: true,
            powershell: windows,
        }),
        context: RequestContext {
            interactive: turn.interactive.unwrap_or(true),
            trigger: asked.invoker.unwrap_or(Trigger::User),
            running_forks: asked.running_forks,
        },
        session: Some(skill_session(state, plugin, windows)),
        policy: Some(ExpandPolicy {
            hooks_locked_to_plugins: Some(state.gates.plugin_only_hooks),
            managed_permission_rules_only: Some(managed_permission_rules_only(state)),
        }),
        cwd: Some(turn.cwd),
        command_environment: Some(hosts.command_environment),
        bash_output_max_chars: asked.bash_output_max_chars,
        bare: asked.bare,
        bare_repository,
        signal,
    };
    let skill = Source::deserialize(JsValue::Object(content))
        .map_err(|error| ExpandFailure::Skill(error.to_string()))?;
    let expansion = expand_skill(&skill, &request, hosts.ports)
        .await
        .map_err(ExpandFailure::Port)?;
    to_js_value(&expansion).map_err(|error| ExpandFailure::Skill(error.to_string()))
}

crate::registry::exports! {
    "host/session-skill-expand" {
        "INVOKER_OF" => ok || INVOKER_OF.into_iter().collect::<IndexMap<_, _>>();
        "failed" => ok |name: String, message: String| failed(&name, &message);
    }
}
