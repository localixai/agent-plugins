//! Ported from `src/settings/sources.ts` at sha256:f36c86e25968, held to its vectors.
//!
//! Where a host's settings come from. The kit knows no file path, MDM profile, registry value or
//! server-managed fetch: the host reads each source it has and hands over its raw JSON, either
//! parsed or as text. Choosing among managed sources (`managedSourcesBehavior`, `policyHelper`) is
//! the host's, not the kit's. Optional: a host may build layers with `readSettingsLayer` itself.
//!
//! The host's `SettingsSources` is a port: `read(scope, signal)`, and the optional `label(scope)`
//! and `managed(signal)`. A read that fails rejects the whole load, as the package's does.

use serde::Serialize;

use crate::format::issues::PluginIssue;
use crate::js::json_parse::json_parse;
use crate::js::{JsObject, JsValue, promise_all, trim};
use crate::ports::signal::Signal;
use crate::ports::{BoxFuture, PortFailure};
use crate::settings::broken_file::{broken_source, stops_startup};
use crate::settings::layers::{POLICY_SCOPES, PolicyLayer, PolicyScope};
use crate::settings::managed::compose::{ComposeOptions, ManagedBehavior, ManagedComposition};
use crate::settings::managed::load::{ManagedReads, compose_managed_reads};
use crate::settings::managed::parent::{ParentComposition, parent_settings_of};
use crate::settings::read_layer::read_settings_layer;

/// Where a host's settings come from.
pub trait SettingsSources: Send + Sync {
    /// The source's JSON (an object, or its text); `None` when the source does not exist.
    fn read<'a>(
        &'a self,
        scope: PolicyScope,
        signal: &'a Signal,
    ) -> BoxFuture<'a, Result<Option<JsValue>, PortFailure>>;

    /// What names the source in a report: the file's path, `per-user managed preferences`,
    /// `Registry: HKLM\SOFTWARE\Policies\ClaudeCode\Settings` (errors.md, "Managed settings
    /// document could not be parsed"). Without it a report names no source.
    fn label(&self, _scope: PolicyScope) -> Option<String> {
        None
    }

    /// What a machine holds at every managed source (remote settings, MDM policy, the managed
    /// files, the HKCU registry), or `None` when the host does not say. When the host has it, the
    /// kit chooses among them and composes the managed tier (`managedSourcesBehavior`,
    /// managed-settings.md, "How Claude Code combines managed sources") and `read(Managed)` is not
    /// asked.
    fn managed<'a>(
        &'a self,
        _signal: &'a Signal,
    ) -> Option<BoxFuture<'a, Result<ManagedReads, PortFailure>>> {
        None
    }
}

/// A source's JSON as a value, or the issue that skips it.
type Parsed = Result<JsValue, PluginIssue>;

fn parse_source(scope: PolicyScope, raw: JsValue, source: Option<&str>) -> Parsed {
    let JsValue::String(text) = &raw else {
        return Ok(raw);
    };
    // An empty `managed-settings.json` counts as `{}` (errors.md).
    if trim(text).is_empty() {
        return Ok(JsValue::Object(JsObject::new()));
    }
    json_parse(text).map_err(|why| broken_source(scope, Some(&why), source))
}

/// What loading every source came to.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LoadedSettings {
    /// The sources that exist and could be read, highest first; none when `fatal`.
    pub layers: Vec<PolicyLayer>,
    /// What reading them reported.
    pub issues: Vec<PluginIssue>,
    /// A managed document that is present and does not parse as a JSON object: Claude Code "exits with
    /// code 1 at startup instead of running without the policy the document carries" (errors.md). The
    /// host stops and reports `issues`; no layer is returned, so none runs without the policy.
    pub fatal: bool,
}

/// Reads each of `scopes` through `sources.read`, a source at a time into a layer.
async fn load_scopes(
    sources: &dyn SettingsSources,
    signal: &Signal,
    scopes: &[PolicyScope],
) -> Result<LoadedSettings, PortFailure> {
    let reads = scopes
        .iter()
        .map(|scope| sources.read(*scope, signal))
        .collect();
    let raws = promise_all(reads)
        .await
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    let mut layers = Vec::new();
    let mut issues = Vec::new();
    let mut fatal = false;
    for (scope, raw) in scopes.iter().copied().zip(raws) {
        let Some(raw) = raw.filter(|raw| !raw.is_undefined()) else {
            continue;
        };
        let source = sources.label(scope);
        let issue = match parse_source(scope, raw, source.as_deref()) {
            Ok(value @ JsValue::Object(_)) => {
                let read = read_settings_layer(scope, &value, source.as_deref());
                layers.push(read.layer);
                issues.extend(read.issues);
                continue;
            }
            Ok(_) => broken_source(scope, None, source.as_deref()),
            Err(issue) => issue,
        };
        issues.push(issue);
        fatal = fatal || stops_startup(scope);
    }
    Ok(LoadedSettings {
        layers: if fatal { Vec::new() } else { layers },
        issues,
        fatal,
    })
}

fn parent_composition(composition: &ManagedComposition) -> ParentComposition {
    let behavior = match composition.behavior {
        ManagedBehavior::Merge => "merge",
        ManagedBehavior::FirstWins => "first-wins",
    };
    ParentComposition {
        layer: composition.layer.clone(),
        behavior: behavior.to_owned(),
        has_managed_settings: composition.has_managed_settings,
        parent_merge: composition.parent_merge,
        admins: composition.admins.clone(),
    }
}

fn has_keys(settings: &JsValue) -> bool {
    settings
        .as_object()
        .is_some_and(|members| !members.is_empty())
}

/// The managed tier from every managed source the machine holds, with the host's parent settings
/// beside it: the parent layer is dropped, or cut down to what the managed policy lets stand
/// (managed-settings.md, "Let an embedding host add policy"), and the HKCU registry applies only when no
/// restrictive parent settings were passed.
async fn load_with_managed(
    sources: &dyn SettingsSources,
    managed: BoxFuture<'_, Result<ManagedReads, PortFailure>>,
    signal: &Signal,
    scopes: &[PolicyScope],
) -> Result<LoadedSettings, PortFailure> {
    let others_scopes: Vec<PolicyScope> = scopes
        .iter()
        .copied()
        .filter(|scope| *scope != PolicyScope::Managed)
        .collect();
    let others = load_scopes(sources, signal, &others_scopes).await?;
    let parent = others
        .layers
        .iter()
        .find(|layer| layer.scope == PolicyScope::Parent);
    let parent_restrictive = parent.is_some_and(|layer| has_keys(&layer.settings));
    let reads = managed.await?;
    let options = ComposeOptions {
        parent_restrictive: Some(parent_restrictive),
    };
    let composition = compose_managed_reads(&reads, options);
    let mut issues = composition.issues.clone();
    issues.extend(others.issues);
    if composition.fatal || others.fatal {
        return Ok(LoadedSettings {
            layers: Vec::new(),
            issues,
            fatal: true,
        });
    }
    let ruled = parent_composition(&composition);
    let kept: Vec<PolicyLayer> = others
        .layers
        .into_iter()
        .filter_map(|layer| {
            if layer.scope != PolicyScope::Parent {
                return Some(layer);
            }
            let settings = parent_settings_of(&ruled, &layer.settings).settings;
            // The parent's unreadable keys stay recorded: their fail-closed floors still apply.
            (!settings.is_undefined()).then_some(PolicyLayer { settings, ..layer })
        })
        .collect();
    let has_managed = !composition.used.is_empty() || has_keys(&composition.layer.settings);
    let layers = if has_managed {
        std::iter::once(composition.layer).chain(kept).collect()
    } else {
        kept
    };
    Ok(LoadedSettings {
        layers,
        issues,
        fatal: false,
    })
}

/// How the sources are read.
#[derive(Clone, Debug, Default)]
pub struct LoadOptions {
    /// Ends the reads.
    pub signal: Signal,
    /// The scopes to read, every one by default.
    pub scopes: Option<Vec<PolicyScope>>,
}

/// Reads every scope the host has, in precedence order, into layers. A broken user, project, local or
/// `--settings` source is skipped; a broken managed one is `fatal`. A host that says what each managed
/// source holds (`SettingsSources.managed`) gets the managed tier composed by the kit.
///
/// # Errors
///
/// A source's failure: the package's load rejects as a whole.
pub async fn load_settings_layers(
    sources: &dyn SettingsSources,
    options: &LoadOptions,
) -> Result<LoadedSettings, PortFailure> {
    let scopes = options
        .scopes
        .clone()
        .unwrap_or_else(|| POLICY_SCOPES.to_vec());
    let managed = scopes
        .contains(&PolicyScope::Managed)
        .then(|| sources.managed(&options.signal))
        .flatten();
    match managed {
        None => load_scopes(sources, &options.signal, &scopes).await,
        Some(managed) => load_with_managed(sources, managed, &options.signal, &scopes).await,
    }
}
