//! Ported from `src/format/plugin-notes.ts` at sha256:fb937a86c255, held to its vectors.
//!
//! The notes a plugin loads with (spec §2.1 item 3, §2.4, §17.8.2): something about the plugin that
//! did not stop it loading but that `claude plugin list` and `/plugin` show, each with the
//! `noteDetails` type Claude Code gives it. A note is not an issue: the plugin is fine to use.

use serde::{Deserialize, Serialize};

/// The `noteDetails` types, in the package's order.
pub const PLUGIN_NOTE_TYPES: [PluginNoteType; 4] = [
    PluginNoteType::ManifestFieldIgnored,
    PluginNoteType::EngineRangeExempt,
    PluginNoteType::EngineRangeInvalid,
    PluginNoteType::PluginAgentSettingDeprecated,
];

/// One of `PLUGIN_NOTE_TYPES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginNoteType {
    /// A display field of the wrong type was dropped.
    ManifestFieldIgnored,
    /// Outside its Claude Code range, loaded from a local folder.
    EngineRangeExempt,
    /// Its Claude Code range is no range.
    EngineRangeInvalid,
    /// Its `agent` default is deprecated.
    PluginAgentSettingDeprecated,
}

/// A note a plugin loads with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginNote {
    /// The `noteDetails` type of `claude plugin list --json`.
    #[serde(rename = "type")]
    pub kind: PluginNoteType,
    /// The line `claude plugin list` prints after `Note:`.
    pub message: String,
}

/// `note(type, message)`.
#[must_use]
pub fn note(kind: PluginNoteType, message: &str) -> PluginNote {
    PluginNote {
        kind,
        message: message.to_owned(),
    }
}

crate::registry::exports! {
    "format/plugin-notes" {
        "PLUGIN_NOTE_TYPES" => ok || PLUGIN_NOTE_TYPES;
        "note" => ok |kind: PluginNoteType, message: String| note(kind, &message);
    }
}
