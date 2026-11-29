//! Ported from `src/loading/load-notes.ts` at sha256:82c55e868153, held to its vectors.
//!
//! The `engines` check of a load (spec §2.4) and the notes a plugin that loaded carries.

use crate::format::engines::{
    EngineFacts, engine_notes, engine_refusal, engine_refuses, engine_verdict, read_engines,
};
use crate::format::issues::{PluginIssue, error};
use crate::format::plugin_notes::{PluginNote, PluginNoteType, note};
use crate::js::{JsObject, JsValue};

/// What the engines check reads from the load's input (`EngineInput`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EngineInput<'a> {
    /// The running client's version.
    pub client_version: Option<&'a str>,
    /// The plugin is read from a local folder.
    pub local_folder: Option<bool>,
}

fn engines_of(manifest: &JsValue) -> JsValue {
    manifest
        .get("engines")
        .cloned()
        .unwrap_or(JsValue::Undefined)
}

/// The refusal of a plugin whose `engines["claude-code"]` range excludes the running client (spec
/// §2.4): it does not load, unless it is read from a local folder. Without a client version there
/// is nothing to check.
#[must_use]
pub fn engine_gate(manifest: &JsValue, name: &str, input: EngineInput<'_>) -> Option<PluginIssue> {
    let client_version = input.client_version?;
    let verdict = engine_verdict(
        &read_engines(&engines_of(manifest)),
        &EngineFacts {
            client_version: client_version.to_owned(),
            local_folder: input.local_folder == Some(true),
        },
    );
    let outside = verdict.outside.as_deref()?;
    engine_refuses(&verdict).then(|| {
        error(
            "engines.claude-code",
            &engine_refusal(name, outside, client_version),
        )
    })
}

/// Spec §2.4, Judgment J2.9: the note `claude plugin list` adds while a plugin sets `agent`.
const AGENT_DEPRECATED: &str =
    "A plugin's `agent` setting is deprecated and will stop applying in a future release.";

/// The notes of a plugin that loaded: the manifest's, the `engines` ones and the `agent` one.
#[must_use]
pub fn load_notes(
    manifest: &JsValue,
    step_notes: &[PluginNote],
    settings: &JsObject,
    input: EngineInput<'_>,
) -> Vec<PluginNote> {
    let facts = input.client_version.map(|client_version| EngineFacts {
        client_version: client_version.to_owned(),
        local_folder: input.local_folder == Some(true),
    });
    let engines = engine_notes(&read_engines(&engines_of(manifest)), facts.as_ref());
    let mut notes = step_notes.to_vec();
    notes.extend(engines);
    if settings
        .get("agent")
        .is_some_and(|agent| !agent.is_undefined())
    {
        notes.push(note(
            PluginNoteType::PluginAgentSettingDeprecated,
            AGENT_DEPRECATED,
        ));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(range: &str) -> JsValue {
        let text = format!(r#"{{"name":"p","engines":{{"claude-code":"{range}"}}}}"#);
        crate::js::json_parse::json_parse(&text).unwrap_or(JsValue::Undefined)
    }

    #[test]
    fn a_range_that_excludes_the_client_refuses_it_unless_local() {
        let input = EngineInput {
            client_version: Some("2.1.330"),
            local_folder: None,
        };
        let refused = engine_gate(&manifest(">=3.0.0"), "p", input);
        assert_eq!(
            refused.map(|issue| issue.message),
            Some("\"p\" needs Claude Code >=3.0.0, this is 2.1.330".to_owned())
        );
        let local = EngineInput {
            local_folder: Some(true),
            ..input
        };
        assert!(engine_gate(&manifest(">=3.0.0"), "p", local).is_none());
        assert_eq!(
            load_notes(&manifest(">=3.0.0"), &[], &JsObject::new(), local).len(),
            1
        );
        assert!(engine_gate(&manifest(">=3.0.0"), "p", EngineInput::default()).is_none());
    }
}
