//! Ported from `src/ports/mcp-bundle.ts` at sha256:a285aa4d1b6b, held to its vectors.
//! Opening an MCP bundle (plugins/manifest-reference.md, "mcpServers"): the host extracts or
//! downloads it and reads its manifest into a server config.

use serde::{Deserialize, Serialize};

use super::{BoxFuture, PortFailure, Signal};
use crate::js::JsValue;

/// Where an MCP bundle comes from: a path inside the plugin (relative to the plugin root,
/// `/`-separated, no `./`) or an `https://` URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum McpBundleSource {
    /// A path inside the plugin.
    Path {
        /// Root-relative.
        path: String,
    },
    /// A URL.
    Url {
        /// `https://`.
        url: String,
    },
}

/// What the host read from a bundle.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpBundle {
    /// The `name` in the bundle's manifest: the server takes this name.
    pub name: String,
    /// The server config, read as any `mcpServers` entry.
    pub server: JsValue,
    /// The bundle's `user_config` block as its manifest writes it.
    #[serde(default)]
    pub user_config: JsValue,
}

/// The host's bundle extractor.
pub trait McpBundleReader: Send + Sync {
    /// The bundle at `source`, opened under `cache_dir`; `None` when there is nothing there.
    /// `cache_dir` is `mcpb`, relative to the plugins root (`CLAUDE_CODE_PLUGIN_CACHE_DIR`, else
    /// `~/.claude/plugins`), not to the plugin: bundles are extracted outside the plugin's folder
    /// (spec §2.9, §16.6). An uninstall deletes them with the plugin's options
    /// (`uninstallRetention` gives `mcpbDelete`).
    fn open<'a>(
        &'a self,
        source: &'a McpBundleSource,
        cache_dir: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<Result<McpBundle, PortFailure>>>;
}
