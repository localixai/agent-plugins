//! Ported from `src/settings/marketplaces/registry.ts` at sha256:8d13664aa457, held to its vectors.
//!
//! `extraKnownMarketplaces` as the plan a host executes: which marketplaces register, from what,
//! and why a declaration does not (settings-reference.md, `extraKnownMarketplaces`, "Marketplace
//! source types", "Marketplace key aliases"; plugins/org.md, "Require a marketplace and its
//! plugins", "Require plugins per repository", "Allow the official marketplace and your own";
//! plugins/loading.md, "Which marketplaces and plugins auto-update"). Cloning, refreshing and
//! running a `headersHelper` are the host's. The aliases are already rewritten by
//! `readSettingsLayer`.

use std::sync::Arc;

use indexmap::IndexMap;
use serde::Serialize;

use crate::format::issues::PluginIssue;
use crate::js::JsValue;
use crate::settings::context::FolderTrust;
use crate::settings::layers::PolicyScope;
use crate::settings::marketplaces::gate::MarketplaceGate;
use crate::settings::view::PolicyView;

mod decide;
use decide::{
    Declaration, decide, declarations, has_effective_entry, official_enabled_by, plan_name,
};

/// Anthropic's official marketplace, which "needs no `extraKnownMarketplaces` entry when
/// `enabledPlugins` sets one of its plugins to `true`" (plugins/org.md). Its source is the one the
/// docs' allowlist example names ("Allow only the official marketplace").
pub const OFFICIAL_MARKETPLACE: &str = "claude-plugins-official";

/// `OFFICIAL_SOURCE`.
#[must_use]
pub fn official_source() -> JsValue {
    JsValue::Object(
        [
            ("source".to_owned(), JsValue::from("github")),
            (
                "repo".to_owned(),
                JsValue::from("anthropics/claude-plugins-official"),
            ),
        ]
        .into_iter()
        .collect(),
    )
}

/// - `register`: the host adds the marketplace from this entry.
/// - `ignoredUntrusted`: a project, local or `--add-dir` entry in a folder that is not trusted.
/// - `refusedByAllowlist`: the allowlist or blocklist does not let the source in; `issues` says
///   why.
/// - `invalid`: the entry cannot name a marketplace (`issues` says why).
/// - `shadowed`: a higher-precedence file declares the same name; this entry is replaced whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(missing_docs, reason = "the type's comment says what each status is")]
pub enum RegistrationStatus {
    Register,
    IgnoredUntrusted,
    RefusedByAllowlist,
    Invalid,
    Shadowed,
}

/// The entry as the host registers it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedEntry {
    /// The source, as planned.
    pub source: JsValue,
    /// Whether it auto-updates.
    pub auto_update: JsValue,
}

/// One settings file, as the layers order them: two files of one scope have two positions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SettingsFile {
    /// The file's scope.
    pub scope: PolicyScope,
    /// Its position among the layers.
    pub position: usize,
}

/// One declaration and what becomes of it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Registration {
    /// The marketplace's name.
    pub name: String,
    /// The entry.
    pub entry: PlannedEntry,
    /// The file's scope.
    pub from: PolicyScope,
    /// What becomes of it.
    pub status: RegistrationStatus,
    /// The official marketplace declared by an `enabledPlugins` entry, not by an
    /// `extraKnownMarketplaces` one.
    pub implied: bool,
    /// A registered managed entry that sets `autoUpdate`: the user's `/plugin` toggle is refused.
    pub auto_update_fixed: bool,
    /// The settings file whose entry sets `autoUpdate`, by its scope and its position among the
    /// layers; absent when this entry leaves it unset and `entry.autoUpdate` is the default (a
    /// lower entry's value never carries over: "inherits none of its fields"). Judgment
    /// (spec/judgments.md).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_update_from: Option<SettingsFile>,
    /// Why it does not register.
    pub issues: Vec<PluginIssue>,
}

/// The marketplace gate's `check` verdict, as the registry reads it.
#[derive(Clone, Debug)]
pub struct CheckVerdict {
    /// The source is allowed.
    pub allowed: bool,
    /// Why not, when it is not.
    pub message: Option<String>,
}

/// The marketplace gate's `check` (allowlist and blocklist), taken as a function.
pub type SourceCheck = Arc<dyn Fn(&JsValue) -> CheckVerdict + Send + Sync>;

/// What the registry needs from the host, as plain data and one injected check.
#[derive(Clone)]
pub struct RegistryContext {
    /// Whether the user accepted the workspace trust dialog for the folder of that kind of file.
    pub is_folder_trusted: FolderTrust,
    /// Marketplaces Anthropic runs whose `autoUpdate` defaults on; Anthropic's list is not in the
    /// docs.
    pub official_marketplaces: Vec<String>,
    /// The marketplace gate's `check` (allowlist and blocklist), taken as a function.
    pub check: SourceCheck,
}

impl RegistryContext {
    /// Whether the user accepted the workspace trust dialog for the folder of that kind of file.
    fn is_folder_trusted(&self, scope: PolicyScope) -> bool {
        (self.is_folder_trusted)(scope)
    }

    /// The marketplace gate's `check`.
    fn check(&self, source: &JsValue) -> CheckVerdict {
        (self.check)(source)
    }

    /// `check` of `gate`.
    #[must_use]
    pub fn check_of(gate: MarketplaceGate) -> SourceCheck {
        Arc::new(move |source| {
            let verdict = gate.check(source);
            CheckVerdict {
                allowed: verdict.allowed,
                message: verdict.message,
            }
        })
    }
}

/// The registry over a view and its context.
pub struct MarketplaceRegistry {
    view: Arc<dyn PolicyView>,
    context: RegistryContext,
}

impl MarketplaceRegistry {
    /// Every declaration, per name from the highest-precedence file down; names in order of
    /// appearance.
    pub fn registrations(&self) -> Vec<Registration> {
        let by_name = declarations(&*self.view);
        let official = self.context.official_marketplaces.clone();
        let mut planned: IndexMap<String, Vec<Registration>> = IndexMap::new();
        for (name, entries) in by_name {
            let plan = plan_name(&entries, &self.context, &official);
            planned.insert(name, plan);
        }
        let enabled_by = official_enabled_by(&*self.view);
        if let Some(from) = enabled_by
            && !has_effective_entry(planned.get(OFFICIAL_MARKETPLACE))
        {
            let declaration = Declaration {
                name: OFFICIAL_MARKETPLACE.to_owned(),
                entry: JsValue::Object(
                    [("source".to_owned(), official_source())]
                        .into_iter()
                        .collect(),
                ),
                from,
                position: None,
            };
            let implied = decide(&declaration, &self.context, &official);
            planned
                .entry(OFFICIAL_MARKETPLACE.to_owned())
                .or_default()
                .push(Registration {
                    implied: true,
                    ..implied
                });
        }
        planned.into_values().flatten().collect()
    }
}

/// The registry over `view`, with the host's `context`.
#[must_use]
pub fn create_marketplace_registry(
    view: Arc<dyn PolicyView>,
    context: RegistryContext,
) -> MarketplaceRegistry {
    MarketplaceRegistry { view, context }
}
