//! Ported from `src/cli/install-engines.ts` at sha256:f939c4755e0b, held to its vectors.
//!
//! `engines` at `claude plugin install` (spec §2.4, §17.4): a plugin whose `engines["claude-code"]`
//! range excludes the running client does not install; one read from a local folder installs, its
//! success line continued with the note. The host gives the range the plugin declares (the entry's,
//! else its `plugin.json`'s) and picks the version it offers: "the newest version whose range fits".

use serde::{Deserialize, Serialize};

use super::result::{CommandOutput, Extras, command_failed};
use crate::format::engines::{
    EngineFacts, engine_install_suffix, engine_refusal, engine_refuses, engine_verdict,
    read_engines,
};
use crate::js::JsValue;

/// The facts of the version to install.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallEngineFacts {
    /// The `engines` value of the version to install.
    #[serde(default)]
    pub engines: JsValue,
    /// The running client's version, such as `2.1.330`.
    pub client_version: String,
    /// The plugin is read in place from a marketplace added from a local path.
    #[serde(default)]
    pub local_folder: Option<bool>,
}

/// What the check answers.
#[derive(Clone, Debug, Default, Serialize)]
pub struct InstallEngineCheck {
    /// The install's failure, when the range refuses it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal: Option<CommandOutput>,
    /// What the success line continues with; empty when nothing is to be said.
    pub suffix: String,
}

/// The refusal is `Failed to install plugin "<id>": "<name>" needs Claude Code <range>, this is
/// <version>` with `failureCode` `engine_range`: the spec quotes neither (spec/judgments.md, J2.10).
#[must_use]
pub fn install_engine_check(id: &str, facts: Option<&InstallEngineFacts>) -> InstallEngineCheck {
    let Some(facts) = facts else {
        return InstallEngineCheck::default();
    };
    let name = id.rfind('@').map_or(id, |at| id.get(..at).unwrap_or(id));
    let verdict = engine_verdict(
        &read_engines(&facts.engines),
        &EngineFacts {
            client_version: facts.client_version.clone(),
            local_folder: facts.local_folder == Some(true),
        },
    );
    let Some(range) = verdict.outside.as_deref() else {
        return InstallEngineCheck::default();
    };
    if engine_refuses(&verdict) {
        let message = engine_refusal(name, range, &facts.client_version);
        let extras = Extras {
            failure_code: Some("engine_range".to_owned()),
            fields: None,
        };
        return InstallEngineCheck {
            refusal: Some(command_failed(
                "install",
                &format!("Failed to install plugin \"{id}\": {message}"),
                extras,
            )),
            suffix: String::new(),
        };
    }
    InstallEngineCheck {
        refusal: None,
        suffix: engine_install_suffix(name, range, &facts.client_version),
    }
}

crate::registry::exports! {
    "cli/install-engines" {
        "installEngineCheck" => ok |id: String, facts: Option<InstallEngineFacts>| install_engine_check(&id, facts.as_ref());
    }
}
