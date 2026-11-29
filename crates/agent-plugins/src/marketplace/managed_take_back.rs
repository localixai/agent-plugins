//! Ported from `src/marketplace/managed-take-back.ts` at sha256:55dba864d0c9, held to its vectors.
//!
//! A marketplace managed settings declare under a name the user's registry holds from another
//! source (spec §16.31; plugins/troubleshooting.md): the client replaces the user's marketplace
//! with the declared one in an interactive session, but before that it reads
//! `installed_plugins.json` and reaches the declared source. While either fails it keeps the
//! user's marketplace and says why. Pure; the host checks the source and the file and does the
//! replacing.

use serde::{Deserialize, Serialize};

/// What the host knows of the marketplace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeBackFacts {
    /// The marketplace's name.
    pub name: String,
    /// The declared source answered (cloned, downloaded or read).
    pub declared_reachable: bool,
    /// `installed_plugins.json` was read.
    pub records_readable: bool,
    /// The session is interactive: only such a session replaces the marketplace.
    pub interactive: bool,
}

/// Whether to replace the marketplace, and when not, the line that may say why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakeBack {
    /// Replace the user's marketplace now.
    pub replace: bool,
    /// Why it stays, when it stays for a reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Whether to replace the user's marketplace now, or the line that says why it stays.
#[must_use]
pub fn managed_take_back(facts: &TakeBackFacts) -> TakeBack {
    if !facts.records_readable {
        return TakeBack {
            replace: false,
            message: Some(format!(
                "The list of installed plugins (installed_plugins.json) could not be read, so marketplace \"{}\", which managed settings declare, cannot be taken back from another source",
                facts.name
            )),
        };
    }
    if !facts.declared_reachable {
        return TakeBack {
            replace: false,
            message: Some(format!(
                "Marketplace \"{}\", which managed settings declare, stands from another source and cannot be taken back while its declared source is unreachable",
                facts.name
            )),
        };
    }
    TakeBack {
        replace: facts.interactive,
        message: None,
    }
}

crate::registry::exports! {
    "marketplace/managed-take-back" {
        "managedTakeBack" => ok |facts: TakeBackFacts| managed_take_back(&facts);
    }
}
