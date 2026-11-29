//! Ported from `src/host/core-view.ts` at sha256:70e323eab67e, held to its vectors.
//!
//! A core package as the session's plugin machinery sees it (Agent Plugins Extended §18.1.5, J18.15):
//! a plugin to every part of the session that is not a component, known by its id, enabled,
//! restricted, named in conflicts and depended on like any plugin. Its view is a `Plugin` with the
//! package's name and skills and no Claude Code component at all: its `commands/`, `agents/`,
//! `.mcp.json`, `hooks/hooks.json`, `bin/` and `settings.json` are ordinary files (§18.1.1 item 3),
//! no `userConfig` is declared (§18.1.3 item 5) and the manifest is not Claude Code's. Its MCP
//! servers and hook handlers run from the package itself (`core`).
//!
//! Each `Plugin` and `CorePackage` the host gives is copied once, as a [`GivenPlugin`]: the crate
//! tells a core package from a plugin by the copy.

use std::sync::{Arc, OnceLock};

use serde::Deserialize;

use super::catalog::PluginCatalog;
use super::plugin_set::HostPlugin;
use crate::js::{JsObject, JsValue};

/// The core's copy of one plugin the host gave: the `Plugin` as data (a core package's whole view), the package for a core package, and the catalog of its Markdown, read at
/// the first use (`readCatalog`, `createHostState`), so a plugin that never runs has its Markdown
/// neither read nor copied.
#[derive(Debug, Default)]
pub struct GivenPlugin {
    /// The `Plugin` (for a core package, its view).
    pub plugin: JsValue,
    /// The `CorePackage` the view is of; `None` for a Claude Code plugin (`coreOf`).
    pub core: Option<JsValue>,
    /// The catalog once read (`catalog`, `known_catalog`).
    pub catalog: OnceLock<Arc<PluginCatalog>>,
}

impl GivenPlugin {
    /// The plugin's manifest name.
    #[must_use]
    pub fn name(&self) -> &str {
        self.plugin
            .get("name")
            .and_then(JsValue::as_str)
            .unwrap_or_default()
    }

    /// The catalog, when it was read.
    #[must_use]
    pub fn known_catalog(&self) -> Option<Arc<PluginCatalog>> {
        self.catalog.get().cloned()
    }

    /// The catalog, read once by `read`.
    pub(crate) fn catalog(
        &self,
        read: impl FnOnce() -> Result<PluginCatalog, String>,
    ) -> Result<Arc<PluginCatalog>, String> {
        if let Some(known) = self.catalog.get() {
            return Ok(Arc::clone(known));
        }
        let made = Arc::new(read()?);
        Ok(Arc::clone(self.catalog.get_or_init(|| made)))
    }
}

/// The view of a package: a plugin with the package's name and skills and no component.
#[must_use]
fn core_plugin_view(core: &JsValue) -> JsValue {
    let empty_list = || JsValue::Array(Vec::new());
    let empty_map = || JsValue::Object(JsObject::new());
    let member = |name: &str| core.get(name).cloned().unwrap_or_default();
    JsValue::Object(JsObject::from([
        ("name".to_owned(), member("name")),
        ("manifest".to_owned(), JsValue::Undefined),
        ("skills".to_owned(), member("skills")),
        ("commands".to_owned(), empty_list()),
        ("agents".to_owned(), empty_list()),
        ("hooks".to_owned(), empty_map()),
        ("mcpServers".to_owned(), empty_map()),
        ("mcpBundles".to_owned(), empty_map()),
        ("lspServers".to_owned(), empty_map()),
        ("monitors".to_owned(), empty_list()),
        ("outputStyles".to_owned(), empty_list()),
        ("workflows".to_owned(), empty_list()),
        ("themes".to_owned(), empty_list()),
        ("settings".to_owned(), empty_map()),
        ("userConfig".to_owned(), empty_map()),
        ("bin".to_owned(), empty_list()),
        ("hasBin".to_owned(), JsValue::Bool(false)),
    ]))
}

/// A core package's copy and its view.
#[derive(Debug)]
pub struct CoreGiven {
    /// The core's copy.
    pub given: Arc<GivenPlugin>,
    /// The view the host's `HostPlugin` carries.
    pub view: JsValue,
}

/// The core's copy of a plugin the host gave.
#[must_use]
pub fn plugin_data(plugin: JsValue) -> Arc<GivenPlugin> {
    Arc::new(GivenPlugin {
        plugin,
        ..GivenPlugin::default()
    })
}

/// The core's copy of a core package the host gave, with its view.
#[must_use]
pub fn core_package_data(package: JsValue) -> CoreGiven {
    let view = core_plugin_view(&package);
    let given = Arc::new(GivenPlugin {
        plugin: view.clone(),
        core: Some(package),
        ..GivenPlugin::default()
    });
    CoreGiven { given, view }
}

/// A core package the host gave (`HostCorePackage`).
#[derive(Debug, Deserialize)]
pub struct HostCorePackage {
    /// The `name@marketplace` id.
    pub id: String,
    /// The `CorePackage`.
    pub package: JsValue,
    /// Whether the host runs it, when the host decides.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// Where it came from.
    #[serde(default)]
    pub source: JsValue,
}

/// A core package the host was given, as the plugin set takes it.
#[must_use]
pub fn host_plugin_of_core(entry: HostCorePackage) -> HostPlugin {
    HostPlugin {
        id: entry.id,
        plugin: core_package_data(entry.package).given,
        enabled: entry.enabled,
        source: entry.source,
        given: 0,
    }
}

crate::registry::exports! {
    "host/core-view" {
        "hostPluginOfCore" => ok |entry: HostCorePackage| host_plugin_of_core(entry);
    }
}
