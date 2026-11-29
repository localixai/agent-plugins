//! Part of the port of `src/marketplace/node-deps-spec.ts`: reading a package.json, and the
//! refusals of its specifiers.

use super::dependency_refusal;
use crate::js::{JsObject, JsValue, property_order};
use crate::protocol::is_record::is_record;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// The sections of a `package.json` that list dependencies.
pub const DEPENDENCY_SECTIONS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

/// The string entries of a dependency object; anything else lists nothing.
#[must_use]
pub fn read_dependency_map(value: &JsValue) -> IndexMap<String, String> {
    let Some(members) = value.as_object().filter(|_| is_record(value)) else {
        return IndexMap::new();
    };
    property_order(members)
        .into_iter()
        .filter_map(|(name, entry)| Some((name.clone(), entry.as_str()?.to_owned())))
        .collect()
}

/// A parsed `package.json` value narrowed to the parts the install reads; `'unreadable'` for a value that is not an object.
#[must_use]
pub fn read_package_json(value: &JsValue) -> JsValue {
    let Some(members) = value.as_object().filter(|_| is_record(value)) else {
        return JsValue::from("unreadable");
    };
    let mut out = JsObject::new();
    for section in DEPENDENCY_SECTIONS {
        let map = read_dependency_map(members.get(section).unwrap_or(&JsValue::Undefined));
        if !map.is_empty() {
            let entries: JsObject = map
                .into_iter()
                .map(|(name, specifier)| (name, JsValue::from(specifier)))
                .collect();
            out.insert(section.to_owned(), JsValue::Object(entries));
        }
    }
    for kept in ["overrides", "patchedDependencies"] {
        if let Some(entry) = members.get(kept) {
            out.insert(kept.to_owned(), entry.clone());
        }
    }
    JsValue::Object(out)
}

/// The parts of a plugin's `package.json` the dependency install looks at.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageJson {
    /// `dependencies`.
    #[serde(default)]
    pub dependencies: Option<IndexMap<String, String>>,
    /// `devDependencies`.
    #[serde(default)]
    pub dev_dependencies: Option<IndexMap<String, String>>,
    /// `optionalDependencies`.
    #[serde(default)]
    pub optional_dependencies: Option<IndexMap<String, String>>,
    /// `peerDependencies`.
    #[serde(default)]
    pub peer_dependencies: Option<IndexMap<String, String>>,
    /// npm `overrides`, present as written.
    #[serde(default)]
    pub overrides: Option<JsValue>,
    /// Bun `patchedDependencies`, present as written.
    #[serde(default)]
    pub patched_dependencies: Option<JsValue>,
}

impl PackageJson {
    /// `packageJson[section]`.
    #[must_use]
    pub fn section(&self, section: &str) -> Option<&IndexMap<String, String>> {
        match section {
            "dependencies" => self.dependencies.as_ref(),
            "devDependencies" => self.dev_dependencies.as_ref(),
            "optionalDependencies" => self.optional_dependencies.as_ref(),
            "peerDependencies" => self.peer_dependencies.as_ref(),
            _ => None,
        }
    }
}

/// One dependency that gets no install.
#[derive(Clone, Debug, Serialize)]
pub struct SpecifierRefusal {
    /// Its section.
    pub section: &'static str,
    /// The package's name.
    pub name: String,
    /// What it asks for.
    pub specifier: String,
    /// Why it gets no install.
    pub reason: &'static str,
}

/// Every dependency of `package.json` that is not a registry package, with the reason.
#[must_use]
pub fn specifier_refusals(package_json: &PackageJson) -> Vec<SpecifierRefusal> {
    DEPENDENCY_SECTIONS
        .into_iter()
        .flat_map(|section| {
            package_json
                .section(section)
                .into_iter()
                .flatten()
                .filter_map(move |(name, specifier)| {
                    let reason = dependency_refusal(specifier)?;
                    Some(SpecifierRefusal {
                        section,
                        name: name.clone(),
                        specifier: specifier.clone(),
                        reason,
                    })
                })
        })
        .collect()
}
