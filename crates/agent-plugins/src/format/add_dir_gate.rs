//! Ported from `src/format/add-dir-gate.ts` at sha256:95b73c65c035, held to its vectors.
//!
//! What a directory passed with `--add-dir` contributes to plugins (spec §16.4.6;
//! plugins/loading.md, "Enabled in an --add-dir directory but not loaded"): only the
//! `enabledPlugins` and `extraKnownMarketplaces` keys of its two settings files, each file only
//! when its setting sources load (`--setting-sources`, all three by default), and only once the
//! user has saved workspace trust for the directory. Answering the prompt `--add-dir` shows does
//! not save that trust. Pure: the host knows the trust, the sources and the terminal, and reads
//! the files.

use serde::{Deserialize, Serialize};

/// A setting source of the official types (`SettingSource`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingSource {
    /// The user's settings.
    User,
    /// The project's shared settings.
    Project,
    /// The project's local settings.
    Local,
}

/// One of the two settings files of an added directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddDirFile {
    /// `.claude/settings.json`.
    #[serde(rename = ".claude/settings.json")]
    Settings,
    /// `.claude/settings.local.json`.
    #[serde(rename = ".claude/settings.local.json")]
    SettingsLocal,
}

/// The facts of one file of an added directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDirFacts {
    /// The file.
    pub file: AddDirFile,
    /// The setting sources this session loads.
    pub setting_sources: Vec<SettingSource>,
    /// The user saved workspace trust for the directory (a session started there, or the trust
    /// key).
    pub trust_saved: bool,
    /// An interactive terminal session: there an untrusted directory's `true` entries are
    /// skipped too.
    pub interactive: bool,
}

/// Which of the two keys of one file are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDirReads {
    /// Whether the file's `enabledPlugins` entries set to `true` are read.
    pub enabled_plugins: bool,
    /// Whether its `extraKnownMarketplaces` is read.
    pub extra_known_marketplaces: bool,
}

/// The setting sources each file of the added directory needs (§16.4.6 item 2).
const fn needs(file: AddDirFile) -> &'static [SettingSource] {
    match file {
        AddDirFile::Settings => &[SettingSource::Project],
        AddDirFile::SettingsLocal => &[SettingSource::Project, SettingSource::Local],
    }
}

/// Which of the two keys of one file of an added directory are read.
#[must_use]
pub fn add_dir_reads(facts: &AddDirFacts) -> AddDirReads {
    let loaded = needs(facts.file)
        .iter()
        .all(|source| facts.setting_sources.contains(source));
    if !loaded {
        return AddDirReads {
            enabled_plugins: false,
            extra_known_marketplaces: false,
        };
    }
    AddDirReads {
        enabled_plugins: facts.trust_saved || !facts.interactive,
        extra_known_marketplaces: facts.trust_saved,
    }
}

crate::registry::exports! {
    "format/add-dir-gate" {
        "addDirReads" => ok |facts: AddDirFacts| add_dir_reads(&facts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_file_needs_both_sources() {
        let facts = AddDirFacts {
            file: AddDirFile::SettingsLocal,
            setting_sources: vec![SettingSource::Project],
            trust_saved: true,
            interactive: true,
        };
        assert!(!add_dir_reads(&facts).enabled_plugins);
    }
}
