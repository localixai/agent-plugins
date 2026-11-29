//! Part of the port of `src/format/marketplace/types.ts`: the marketplace source union.

use super::{MarketplaceEntry, Owner};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// A marketplace source (`MarketplaceSourceKind`); the `path` of git sources defaults to
/// `.claude-plugin/marketplace.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum MarketplaceSource {
    /// A file at a URL.
    #[serde(rename = "url")]
    Url {
        /// The URL.
        url: String,
        /// Its headers.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        headers: Option<IndexMap<String, String>>,
        /// The helper that makes them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        headers_helper: Option<String>,
    },
    /// A GitHub repository.
    #[serde(rename = "github")]
    Github {
        /// `owner/name`.
        repo: String,
        /// The file. Before `ref`: the order `parseMarketplaceSource` builds a source in.
        path: String,
        /// A branch or tag.
        #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
        reference: Option<String>,
        /// The folders to fetch.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sparse_paths: Option<Vec<String>>,
        /// Accepted and has no effect (marketplace-reference.md, "Fields by type"); kept so a
        /// source round-trips.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skip_lfs: Option<bool>,
    },
    /// Any git repository.
    #[serde(rename = "git")]
    Git {
        /// The URL.
        url: String,
        /// The file. Before `ref`: the order `parseMarketplaceSource` builds a source in.
        path: String,
        /// A branch or tag.
        #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
        reference: Option<String>,
        /// The folders to fetch.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sparse_paths: Option<Vec<String>>,
        /// Accepted and has no effect (marketplace-reference.md, "Fields by type"); kept so a
        /// source round-trips.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skip_lfs: Option<bool>,
    },
    /// An npm package.
    #[serde(rename = "npm")]
    Npm {
        /// The package.
        package: String,
        /// In the SDK's `source` shape; the marketplace-sources table lists only `package`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<String>,
        /// Its registry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        registry: Option<String>,
    },
    /// A file.
    #[serde(rename = "file")]
    File {
        /// Where.
        path: String,
    },
    /// A folder.
    #[serde(rename = "directory")]
    Directory {
        /// Where.
        path: String,
    },
    /// A marketplace written in the settings.
    #[serde(rename = "settings")]
    Settings {
        /// Its name.
        name: String,
        /// Its entries.
        plugins: Vec<MarketplaceEntry>,
        /// Its owner.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<Owner>,
    },
    /// The skills folder.
    #[serde(rename = "skills-dir")]
    SkillsDir {},
    /// A host pattern.
    #[serde(rename = "hostPattern")]
    HostPattern {
        /// The pattern.
        host_pattern: String,
    },
    /// A path pattern.
    #[serde(rename = "pathPattern")]
    PathPattern {
        /// The pattern.
        path_pattern: String,
    },
}
