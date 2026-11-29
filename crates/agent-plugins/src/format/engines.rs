//! Ported from `src/format/engines.ts` at sha256:e62a24a4f784, held to its vectors.
//!
//! `engines` of `plugin.json` and of a marketplace entry (spec §2.4, §15.4, Judgment J2.10): the
//! Claude Code versions a plugin works on, a node-semver range under `claude-code`. A value that is
//! not a range, or an `engines` that is not an object, is ignored at load; other keys are ignored.
//! The validator's findings for it are the core's own (`engines_findings`).

use serde::{Deserialize, Serialize};

use super::validate::finding::{Finding, error_at, warning_at};
use super::validate::received::kind_of;
use crate::format::plugin_notes::{PluginNote, PluginNoteType, note};
use crate::js::JsValue;
use crate::protocol::is_record::is_record;
use crate::semver::{Options, compare, parse, satisfies_with, valid_range};

/// The `claude-code` value that is not a range.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvalidRange {
    /// The value as written.
    pub value: JsValue,
}

/// What loading takes from an `engines` value: the range, or the `claude-code` value that is not
/// one (`invalid`), or neither.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EnginesRead {
    /// The range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
    /// The `claude-code` value that is not a range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalid: Option<InvalidRange>,
}

/// `readEngines(value)`.
#[must_use]
pub fn read_engines(value: &JsValue) -> EnginesRead {
    let Some(range) = value
        .as_object()
        .and_then(|members| members.get("claude-code"))
    else {
        return EnginesRead::default();
    };
    match range.as_str() {
        Some(text) if valid_range(text).is_some() => EnginesRead {
            range: Some(text.to_owned()),
            invalid: None,
        },
        _ => EnginesRead {
            range: None,
            invalid: Some(InvalidRange {
                value: range.clone(),
            }),
        },
    }
}

fn shown(value: &JsValue) -> String {
    match value.as_str() {
        Some(text) => format!("\"{text}\""),
        None => kind_of(value).to_owned(),
    }
}

/// Whether the running client may install, update or load the plugin (§2.4): `outside` is the range
/// that excludes it, absent when it fits; `exempt` says it loads anyway from a local folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineVerdict {
    /// The range that excludes the client.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<String>,
    /// It loads anyway, from a local folder.
    pub exempt: bool,
}

/// The client's facts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineFacts {
    /// The running client's version, such as `2.1.330`.
    pub client_version: String,
    /// `--plugin-dir`, or a plugin loaded in place from a marketplace added from a local path.
    pub local_folder: bool,
}

/// A valid range that excludes the client refuses the plugin, except from a local folder.
#[must_use]
pub fn engine_verdict(read: &EnginesRead, facts: &EngineFacts) -> EngineVerdict {
    let including = Options {
        include_prerelease: true,
    };
    match read.range.as_deref() {
        Some(range) if !satisfies_with(&facts.client_version, range, including) => EngineVerdict {
            outside: Some(range.to_owned()),
            exempt: facts.local_folder,
        },
        _ => EngineVerdict::default(),
    }
}

/// True when the plugin must not install, update or load.
#[must_use]
pub const fn engine_refuses(verdict: &EngineVerdict) -> bool {
    verdict.outside.is_some() && !verdict.exempt
}

/// The `engine-range-exempt` and `engine-range-invalid` notes a plugin loads with; without the
/// client's facts only the second can be known.
#[must_use]
pub fn engine_notes(read: &EnginesRead, facts: Option<&EngineFacts>) -> Vec<PluginNote> {
    if let Some(invalid) = &read.invalid {
        return vec![note(
            PluginNoteType::EngineRangeInvalid,
            &format!(
                "Its Claude Code range {} isn't a version range, so it's ignored",
                shown(&invalid.value)
            ),
        )];
    }
    let Some(facts) = facts else {
        return Vec::new();
    };
    match engine_verdict(read, facts) {
        EngineVerdict {
            outside: Some(outside),
            exempt: true,
        } => vec![note(
            PluginNoteType::EngineRangeExempt,
            &format!(
                "It needs Claude Code {outside}, this is {}. It loads anyway, because it's read from a local folder",
                facts.client_version
            ),
        )],
        _ => Vec::new(),
    }
}

/// Why a plugin outside its range does not install, update or load. The spec quotes no message
/// for the refusal; this wording is the kit's (spec/judgments.md, J2.10).
#[must_use]
pub fn engine_refusal(name: &str, range: &str, client_version: &str) -> String {
    format!("\"{name}\" needs Claude Code {range}, this is {client_version}")
}

/// What the install success line continues with for a local-folder plugin outside its range (§17.4).
#[must_use]
pub fn engine_install_suffix(name: &str, range: &str, client_version: &str) -> String {
    format!(
        ". Note: \"{name}\" needs Claude Code {range}, this is {client_version}, but loads anyway because it's read from a local folder"
    )
}

/// A version an install or update could take, with the `engines` it declares.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngineCandidate {
    /// The version.
    pub version: String,
    /// Its `engines`.
    #[serde(default)]
    pub engines: JsValue,
}

/// "An install or update picks the newest version whose range fits" (spec §2.4): the highest semver
/// among the candidates the client may take; `None` when none fits. A candidate whose version is
/// not semver is not compared (the kit's reading, spec/judgments.md, J2.10). Which versions exist, and
/// their `engines`, is what the host fetched (`<plugin>--v<version>` tags, §16.23).
#[must_use]
pub fn newest_fitting_version(
    candidates: &[EngineCandidate],
    facts: &EngineFacts,
) -> Option<String> {
    let mut fitting: Vec<&String> = candidates
        .iter()
        .filter(|one| parse(&one.version).is_some())
        .filter(|one| !engine_refuses(&engine_verdict(&read_engines(&one.engines), facts)))
        .map(|one| &one.version)
        .collect();
    // `toSorted(rcompare)`: stable, the highest first; every version here parses.
    fitting.sort_by(|a, b| compare(b, a).unwrap_or_default().cmp(&0));
    fitting.first().map(|version| (*version).clone())
}

/// The validator's findings for an `engines` value, at `<prefix>` and `<prefix>.claude-code`.
#[must_use]
pub fn engines_findings(value: &JsValue, prefix: &str) -> Vec<Finding> {
    if !is_record(value) {
        return vec![warning_at(
            prefix,
            &format!(
                "'engines' must be an object such as {{ \"claude-code\": \">=2.1.0\" }}; got {}. It will be ignored at load time.",
                kind_of(value)
            ),
        )];
    }
    let Some(invalid) = read_engines(value).invalid else {
        return Vec::new();
    };
    vec![error_at(
        &format!("{prefix}.claude-code"),
        &format!(
            "Must be a version range such as \">=2.1.0\"; got {}. It will be ignored at load time.",
            shown(&invalid.value)
        ),
    )]
}

crate::registry::exports! {
    "format/engines" {
        "readEngines" => ok |value: JsValue| read_engines(&value);
        "enginesFindings" => ok |value: JsValue, prefix: Option<String>| engines_findings(&value, prefix.as_deref().unwrap_or("engines"));
        "engineVerdict" => ok |read: EnginesRead, facts: EngineFacts| engine_verdict(&read, &facts);
        "engineRefuses" => ok |verdict: EngineVerdict| engine_refuses(&verdict);
        "engineNotes" => ok |read: EnginesRead, facts: Option<EngineFacts>| engine_notes(&read, facts.as_ref());
        "engineRefusal" => ok |name: String, range: String, client_version: String| engine_refusal(&name, &range, &client_version);
        "engineInstallSuffix" => ok |name: String, range: String, client_version: String| engine_install_suffix(&name, &range, &client_version);
        "newestFittingVersion" => ok |candidates: Vec<EngineCandidate>, facts: EngineFacts| newest_fitting_version(&candidates, &facts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::JsObject;

    fn engines(range: JsValue) -> JsValue {
        JsValue::from(
            [("claude-code".to_owned(), range)]
                .into_iter()
                .collect::<JsObject>(),
        )
    }

    #[test]
    fn a_range_reads_and_anything_else_is_invalid() {
        assert_eq!(
            read_engines(&engines(JsValue::from(">=2.1.0")))
                .range
                .as_deref(),
            Some(">=2.1.0")
        );
        assert!(
            read_engines(&engines(JsValue::from("not a range")))
                .invalid
                .is_some()
        );
        assert_eq!(read_engines(&JsValue::from("x")), EnginesRead::default());
        let found = engines_findings(&engines(JsValue::from(2.0)), "engines");
        assert_eq!(found.len(), 1);
        assert!(engines_findings(&JsValue::Null, "engines").len() == 1);
    }
}
