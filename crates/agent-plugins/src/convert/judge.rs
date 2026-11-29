//! Ported from `src/convert/judge.ts` at sha256:68b6ba9f5522, held to its vectors.
//!
//! What each target makes of a conversion's output before it is written (Agent Plugins Extended
//! §18.4.1 items 1 and 3), over the folder as it would be (`overlayFiles`).

use serde::Deserialize as _;

use crate::convert::notes::{ConversionNote, reported, stop};
use crate::convert::to_core::components::{PluginComponents, component_notes_as};
use crate::format::issues::Severity;
use crate::format::load_files::Files;
use crate::js::value::to_js_value;
use crate::loading::core::load_core::{LoadCorePackageInput, load_core_package};
use crate::loading::plugin_model::Plugin;
use crate::ports::PortFailure;
use crate::ports::Signal;

/// A core package converted to Claude Code: the Claude Code locations the core never read
/// (`commands/`, `agents/`, `settings.json`, …, §18.1.1 item 3) now load in Claude Code, a behaviour
/// the core package did not have; each is reported.
#[must_use]
pub fn claude_code_extras(plugin: Option<&Plugin>) -> Vec<ConversionNote> {
    let Some(components) = plugin
        .and_then(|plugin| to_js_value(plugin).ok())
        .and_then(|value| PluginComponents::deserialize(value).ok())
    else {
        return Vec::new();
    };
    component_notes_as(
        &components,
        false,
        reported,
        "was an ordinary file of the core package and now loads in Claude Code",
    )
}

/// A Claude Code plugin converted to the core: the written files must load (core §5–§7): a manifest
/// that rejects the package, or a server or handler the loader skips, stops the conversion. A skill
/// the core skips is already reported, and its file is not written by the conversion.
///
/// # Errors
///
/// A file the host refused to read.
pub async fn core_output_problems(
    overlay: Files,
    signal: Option<Signal>,
) -> Result<Vec<ConversionNote>, PortFailure> {
    let loaded = load_core_package(LoadCorePackageInput {
        files: overlay,
        extensions: None,
        transports: None,
        icon_formats: None,
        signal,
    })
    .await?;
    Ok(loaded
        .issues
        .into_iter()
        .filter(|found| found.severity == Severity::Error && !found.path.starts_with("skills/"))
        .map(|found| {
            stop(
                found.path,
                None,
                format!("the core loader refuses the output: {}", found.message),
            )
        })
        .collect())
}

crate::registry::exports! {
    "convert/judge" {
        "claudeCodeExtras" => ok |plugin: Option<Plugin>| claude_code_extras(plugin.as_ref());
    }
}
