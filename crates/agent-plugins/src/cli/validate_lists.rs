//! Ported from `src/cli/validate-lists.ts` at sha256:7eb301467da4, held to its vectors.
//!
//! What `claude plugin validate` lists after the findings of a plugin run (spec §17.13.4,
//! Judgment J17.36): `provides`, the plugin's components by kind, and `hosts`, the hosts it names
//! and the parts that could reach others but were not read for them. Neither is a finding: they
//! never change the verdict. A run that cannot list them (a marketplace or a components-only run)
//! gives `null`.
//!
//! The plugin is the data a `Plugin` holds; [`ListedPlugin`] reads only the members the
//! lists name.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::format::network::declared_hosts;
use crate::js::{JsObject, JsValue};

/// A kind `provides` holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ValidationProvidesKind {
    /// `modules`.
    Modules,
    /// `hooks`.
    Hooks,
    /// `mcpServers`.
    McpServers,
    /// `lspServers`.
    LspServers,
    /// `monitors`.
    Monitors,
    /// `skills`.
    Skills,
    /// `commands`.
    Commands,
    /// `agents`.
    Agents,
    /// `outputStyles`.
    OutputStyles,
    /// `themes`.
    Themes,
    /// `workflows`.
    Workflows,
    /// `bin`.
    Bin,
}

impl ValidationProvidesKind {
    /// Its name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Modules => "modules",
            Self::Hooks => "hooks",
            Self::McpServers => "mcpServers",
            Self::LspServers => "lspServers",
            Self::Monitors => "monitors",
            Self::Skills => "skills",
            Self::Commands => "commands",
            Self::Agents => "agents",
            Self::OutputStyles => "outputStyles",
            Self::Themes => "themes",
            Self::Workflows => "workflows",
            Self::Bin => "bin",
        }
    }
}

use ValidationProvidesKind as K;

mod lines;
pub use lines::validation_list_lines;

/// The kinds `provides` holds, in Claude Code 2.1.330's order: those of `e.provides`
/// (`PROVIDES_KINDS`).
pub const VALIDATION_PROVIDES_KINDS: [ValidationProvidesKind; 12] = [
    K::Modules,
    K::Hooks,
    K::McpServers,
    K::LspServers,
    K::Monitors,
    K::Skills,
    K::Commands,
    K::Agents,
    K::OutputStyles,
    K::Themes,
    K::Workflows,
    K::Bin,
];

/// The components by kind, each kind's names in order.
pub type ValidationProvides = IndexMap<ValidationProvidesKind, Vec<String>>;

/// A part not read for hosts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadPart {
    /// Its kind.
    pub kind: ValidationProvidesKind,
    /// Its name.
    pub name: String,
    /// Why it was not read for hosts: `process`, a part that starts a program.
    pub reason: String,
}

/// Where a host is named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSource {
    /// `declared` or `module`.
    #[serde(rename = "type")]
    pub kind: String,
}

/// A host the plugin names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedHost {
    /// The host.
    pub host: String,
    /// Where it is named.
    pub sources: Vec<HostSource>,
}

/// Whether the manifest declares hosts, and which servers do (2.1.330).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredHosts {
    /// The manifest declares hosts.
    pub plugin: bool,
    /// The servers that declare hosts.
    pub servers: Vec<String>,
}

/// The hosts a plugin names and the parts not read for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationHosts {
    /// The hosts named.
    pub named: Vec<NamedHost>,
    /// The parts not read.
    pub unread: Vec<UnreadPart>,
    /// What is declared.
    pub declared: DeclaredHosts,
}

/// A component read by its name.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    /// Its name.
    #[serde(default)]
    pub name: String,
    /// Its qualified name, when it has one.
    #[serde(default)]
    pub qualified_name: Option<String>,
}

impl Named {
    fn qualified(&self) -> String {
        self.qualified_name.clone().unwrap_or_default()
    }
}

/// The members of a `Plugin` the lists read.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedPlugin {
    /// The manifest.
    #[serde(default)]
    pub manifest: JsValue,
    /// The hooks by event.
    pub hooks: JsObject,
    /// The MCP servers.
    pub mcp_servers: JsObject,
    /// The LSP servers.
    pub lsp_servers: JsObject,
    /// The monitors.
    pub monitors: Vec<Named>,
    /// The skills.
    pub skills: Vec<Named>,
    /// The commands.
    pub commands: Vec<Named>,
    /// The agents.
    pub agents: Vec<Named>,
    /// The output styles.
    pub output_styles: Vec<Named>,
    /// The themes.
    pub themes: Vec<Named>,
    /// The workflows.
    pub workflows: Vec<Named>,
    /// The programs of `bin/`.
    pub bin: Vec<String>,
}

fn base(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_owned()
}

/// Each hook handler, named by its event.
fn hook_names(plugin: &ListedPlugin) -> Vec<String> {
    let groups = |value: &JsValue| value.as_array().cloned().unwrap_or_default();
    plugin
        .hooks
        .iter()
        .flat_map(|(event, value)| {
            groups(value).into_iter().flat_map(move |group| {
                let count = group
                    .get("hooks")
                    .and_then(JsValue::as_array)
                    .map_or(0, Vec::len);
                std::iter::repeat_n(event.clone(), count)
            })
        })
        .collect()
}

/// The components by kind, each named as a session names it (`<plugin>:<skill>`). `modules` are
/// the hooks modules the host's mods loader found, which a `Plugin` does not hold.
#[must_use]
pub fn plugin_provides(plugin: &ListedPlugin, modules: &[String]) -> ValidationProvides {
    let qualified = |parts: &[Named]| parts.iter().map(Named::qualified).collect::<Vec<_>>();
    IndexMap::from([
        (K::Modules, modules.to_vec()),
        (K::Hooks, hook_names(plugin)),
        (K::McpServers, plugin.mcp_servers.keys().cloned().collect()),
        (K::LspServers, plugin.lsp_servers.keys().cloned().collect()),
        (
            K::Monitors,
            plugin
                .monitors
                .iter()
                .map(|monitor| monitor.name.clone())
                .collect(),
        ),
        (K::Skills, qualified(&plugin.skills)),
        (K::Commands, qualified(&plugin.commands)),
        (K::Agents, qualified(&plugin.agents)),
        (K::OutputStyles, qualified(&plugin.output_styles)),
        (
            K::Themes,
            plugin
                .themes
                .iter()
                .map(|theme| theme.name.clone())
                .collect(),
        ),
        (
            K::Workflows,
            plugin
                .workflows
                .iter()
                .map(|workflow| {
                    workflow
                        .qualified_name
                        .clone()
                        .unwrap_or_else(|| workflow.name.clone())
                })
                .collect(),
        ),
        (K::Bin, plugin.bin.iter().map(|path| base(path)).collect()),
    ])
}

/// The parts that start a program, and so could reach hosts the validator cannot read (the kit's
/// set beyond the skills and LSP servers the spec names; spec/judgments.md, J17.36).
const UNREAD_KINDS: [ValidationProvidesKind; 6] = [
    K::Hooks,
    K::McpServers,
    K::LspServers,
    K::Monitors,
    K::Skills,
    K::Bin,
];

fn names_of(provides: &ValidationProvides, kind: ValidationProvidesKind) -> &[String] {
    provides.get(&kind).map_or(&[], Vec::as_slice)
}

/// `spelled` are the hosts the hooks module's `$.http.fetch` and `$.audio.play` calls spell
/// (§10.4.3), each with the source `{ type: 'module' }` (judgment, spec/judgments.md: the spec
/// names `declared` only), after the declared ones; a host both declares and spells has both
/// sources.
#[must_use]
pub fn plugin_hosts(
    plugin: &ListedPlugin,
    provides: &ValidationProvides,
    spelled: &[String],
) -> ValidationHosts {
    let network = plugin.manifest.get("network").cloned().unwrap_or_default();
    let declared = declared_hosts(&network);
    let mut hosts: Vec<String> = Vec::new();
    for host in declared.iter().chain(spelled) {
        if !hosts.contains(host) {
            hosts.push(host.clone());
        }
    }
    let source = |kind: &str| HostSource {
        kind: kind.to_owned(),
    };
    let sources_of = |host: &String| {
        let mut sources = Vec::new();
        if declared.contains(host) {
            sources.push(source("declared"));
        }
        if spelled.contains(host) {
            sources.push(source("module"));
        }
        sources
    };
    ValidationHosts {
        named: hosts
            .iter()
            .map(|host| NamedHost {
                host: host.clone(),
                sources: sources_of(host),
            })
            .collect(),
        unread: UNREAD_KINDS
            .iter()
            .flat_map(|&kind| {
                names_of(provides, kind).iter().map(move |name| UnreadPart {
                    kind,
                    name: name.clone(),
                    reason: "process".to_owned(),
                })
            })
            .collect(),
        declared: DeclaredHosts {
            plugin: !declared.is_empty(),
            servers: Vec::new(),
        },
    }
}

/// What the mods validator says of one hooks module.
#[derive(Debug, Clone, Deserialize)]
pub struct ModModule {
    /// The module's path.
    pub module: String,
    /// What it uses.
    pub uses: JsValue,
}

/// One result of the mods validator (`validateMod`'s `contents`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ModValidationResult {
    /// The modules it read, `null` when none.
    #[serde(default)]
    pub modules: Option<Vec<ModModule>>,
}

/// The two lists of a plugin run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationLists {
    /// The components.
    pub provides: ValidationProvides,
    /// The hosts.
    pub hosts: ValidationHosts,
}

/// `provides` and `hosts` of a plugin run: the plugin's parts, `modules` from the hooks modules
/// the mods validator read, and the hosts the manifest declares and the modules' calls spell.
#[must_use]
pub fn validation_lists(plugin: &ListedPlugin, mods: Vec<ModValidationResult>) -> ValidationLists {
    let modules: Vec<ModModule> = mods
        .into_iter()
        .flat_map(|result| result.modules.unwrap_or_default())
        .collect();
    let provides = plugin_provides(
        plugin,
        &modules
            .iter()
            .map(|one| one.module.clone())
            .collect::<Vec<_>>(),
    );
    let spelled: Vec<String> = modules
        .iter()
        .flat_map(|one| {
            let named = one.uses.get("hosts").and_then(|hosts| hosts.get("named"));
            named
                .and_then(JsValue::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|host| host.as_str().map(str::to_owned))
        .collect();
    let hosts = plugin_hosts(plugin, &provides, &spelled);
    ValidationLists { provides, hosts }
}

crate::registry::exports! {
    "cli/validate-lists" {
        "VALIDATION_PROVIDES_KINDS" => ok || VALIDATION_PROVIDES_KINDS;
        "pluginProvides" => ok |plugin: ListedPlugin, modules: Option<Vec<String>>| plugin_provides(&plugin, &modules.unwrap_or_default());
        "pluginHosts" => ok |plugin: ListedPlugin, provides: ValidationProvides, spelled: Option<Vec<String>>| plugin_hosts(&plugin, &provides, &spelled.unwrap_or_default());
        "validationLists" => ok |plugin: ListedPlugin, mods: Option<Vec<ModValidationResult>>| validation_lists(&plugin, mods.unwrap_or_default());
        "validationListLines" => ok |provides: ValidationProvides, hosts: ValidationHosts| validation_list_lines(&provides, &hosts);
    }
}
