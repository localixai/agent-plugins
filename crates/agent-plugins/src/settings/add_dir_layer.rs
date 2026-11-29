//! Ported from `src/settings/add-dir-layer.ts` at sha256:8716cff9b9e8, held to its vectors.
//!
//! One settings file of a directory passed with `--add-dir`, read as an `addDir` layer.

use serde::{Deserialize, Serialize};

use super::layers::{PolicyLayer, PolicyScope};
use super::read_layer::{LayerRead, read_settings_layer};
use crate::format::add_dir_gate::{AddDirFacts, AddDirFile, SettingSource, add_dir_reads};
use crate::js::{JsObject, JsValue};

/// The facts of one `--add-dir` file but the file itself (`Omit<AddDirFacts, 'file'>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDirOtherFacts {
    /// The setting sources this session loads.
    pub setting_sources: Vec<SettingSource>,
    /// The user saved workspace trust for the directory.
    pub trust_saved: bool,
    /// An interactive terminal session.
    pub interactive: bool,
}

const KEYS: [&str; 2] = ["enabledPlugins", "extraKnownMarketplaces"];

/// One settings file of a directory passed with `--add-dir`, read as an `addDir` layer (spec
/// §16.4.6): of its two keys, only those `addDirReads` admits for this file stay, so a file whose
/// setting sources do not load gives nothing, and in an interactive terminal an untrusted
/// directory gives neither key; outside one its `true` entries are read and its marketplaces
/// still wait for saved trust. `enabledPlugin` and the marketplace registry read the layer as it
/// is kept.
#[must_use]
pub fn read_add_dir_layer(
    file: AddDirFile,
    raw: &JsValue,
    facts: AddDirOtherFacts,
    source: Option<&str>,
) -> LayerRead {
    let read = read_settings_layer(PolicyScope::AddDir, raw, source);
    let admitted = add_dir_reads(&AddDirFacts {
        file,
        setting_sources: facts.setting_sources,
        trust_saved: facts.trust_saved,
        interactive: facts.interactive,
    });
    let admits = |key: &str| match key {
        "enabledPlugins" => admitted.enabled_plugins,
        _ => admitted.extra_known_marketplaces,
    };
    let settings: JsObject = KEYS
        .iter()
        .filter_map(|&key| {
            let value = read
                .layer
                .settings
                .get(key)
                .filter(|value| !value.is_undefined())?;
            admits(key).then(|| (key.to_owned(), value.clone()))
        })
        .collect();
    LayerRead {
        layer: PolicyLayer {
            settings: JsValue::Object(settings),
            ..read.layer
        },
        issues: read.issues,
    }
}

crate::registry::exports! {
    "settings/add-dir-layer" {
        "readAddDirLayer" => ok |file: AddDirFile, raw: JsValue, facts: AddDirOtherFacts, source: Option<String>|
            read_add_dir_layer(file, &raw, facts, source.as_deref());
    }
}
