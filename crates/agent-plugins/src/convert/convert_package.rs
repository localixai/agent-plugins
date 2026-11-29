//! Ported from `src/convert/convert-package.ts` at sha256:ecb3c5e6c8bb, held to its vectors.
//!
//! Converting a plugin root into the other form (Agent Plugins Extended §18.4) through the files
//! port: the form decided, the root loaded, the pure converter run, and its output judged.

use std::sync::Arc;

use serde::Deserialize;

use crate::convert::judge::{claude_code_extras, core_output_problems};
use crate::convert::namespaces::{declares_modules, extension_namespaces};
use crate::convert::notes::{Conversion, ConversionNote, conversion, not_converted, stop};
use crate::convert::overlay::overlay_files;
use crate::convert::to_claude_code::index::{ConvertOptions, CorePackage, core_to_claude_code};
use crate::convert::to_core::index::{ClaudeCodeToCoreOptions, claude_code_to_core};
use crate::format::issues::{PluginIssue, Severity};
use crate::format::load_files::Files;
use crate::js::promise_all;
use crate::js::value::to_js_value;
use crate::loading::core::form::{PluginForm, detect_plugin_form};
use crate::loading::core::load_core::{LoadCorePackageInput, load_core_package};
use crate::loading::load_plugin::{LoadPluginInput, load_plugin};
use crate::loading::validate::validate_plugin::{ValidatePluginInput, validate_plugin};
use crate::ports::PortFailure;
use crate::ports::files::PluginFiles as _;
use crate::ports::{BoxFuture, Signal};

/// What a conversion of a plugin root is given (`ConvertPackageInput`).
#[derive(Clone, Debug)]
pub struct ConvertPackageInput {
    /// Read access to the plugin root; nothing is written through it.
    pub files: Files,
    /// Cancels the reads.
    pub signal: Option<Signal>,
    /// Route every hook handler through a hook adapter (§18.4.4), the default (`ConvertOptions`).
    pub hook_adapter: Option<bool>,
}

impl ConvertPackageInput {
    const fn options(&self) -> ConvertOptions {
        ConvertOptions {
            hook_adapter: self.hook_adapter,
        }
    }
}

/// Converts a plugin root into the other form (Agent Plugins Extended §18.4), reading it through the
/// files port and writing nothing: the form is decided (§1.3), the root loaded by that form's loader
/// (a core package with every extension namespace it carries, so each is reported), the pure
/// converter run, and its output judged before a host writes it. A file the output would overwrite
/// stops the conversion (§18.4.1 item 4: the source form is never touched), and so does output the
/// target does not accept (item 3): `claude plugin validate` errors for a Claude Code plugin, a core
/// component the core loader would skip. A dual package has both forms already and is not converted.
///
/// # Errors
///
/// A file the host refused to read.
pub async fn convert_plugin_package(input: ConvertPackageInput) -> Result<Conversion, PortFailure> {
    let decision = detect_plugin_form(&input.files, input.signal.as_ref()).await?;
    if decision.dual {
        return Ok(conversion(
            "core".to_owned(),
            Vec::new(),
            vec![stop(
                "plugin.json".to_owned(),
                None,
                "the root is already a dual package: both forms are there".to_owned(),
            )],
            None,
        ));
    }
    match decision.form {
        PluginForm::Core => convert_core(input).await,
        PluginForm::ClaudeCode => convert_claude_code(input).await,
    }
}

fn form_name(form: PluginForm) -> String {
    to_js_value(&form)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn load_stops(to: PluginForm, issues: &[PluginIssue]) -> Conversion {
    conversion(
        form_name(to),
        Vec::new(),
        issues
            .iter()
            .filter(|found| found.severity == Severity::Error)
            .map(|found| {
                stop(
                    found.path.clone(),
                    None,
                    format!("the source does not load: {}", found.message),
                )
            })
            .collect(),
        None,
    )
}

/// What the source's own loader skipped: the conversion cannot carry it, and says so.
fn skipped(issues: &[PluginIssue]) -> Vec<ConversionNote> {
    issues
        .iter()
        .filter(|found| found.severity == Severity::Error)
        .map(|found| {
            not_converted(
                found.path.clone(),
                None,
                format!("the source form skips it: {}", found.message),
            )
        })
        .collect()
}

fn with_notes(converted: Conversion, notes: Vec<ConversionNote>) -> Conversion {
    let mut all = notes;
    all.extend(converted.notes);
    conversion(converted.to, converted.files, all, converted.runtime)
}

/// One strategy per source form (K1): `core`.
async fn convert_core(input: ConvertPackageInput) -> Result<Conversion, PortFailure> {
    let (files, signal) = (&input.files, input.signal.clone());
    let extensions = extension_namespaces(files, signal.as_ref()).await?;
    let loaded = load_core_package(LoadCorePackageInput {
        files: files.clone(),
        extensions: Some(extensions),
        transports: None,
        icon_formats: None,
        signal: signal.clone(),
    })
    .await?;
    let Some(package) = loaded
        .package
        .as_ref()
        .and_then(|package| to_js_value(package).ok())
        .and_then(|value| CorePackage::deserialize(value).ok())
    else {
        return Ok(load_stops(PluginForm::ClaudeCode, &loaded.issues));
    };
    let converted = with_notes(
        core_to_claude_code(&package, input.options()),
        skipped(&loaded.issues),
    );
    let judge =
        move |overlay: Files| -> BoxFuture<'static, Result<Vec<ConversionNote>, PortFailure>> {
            Box::pin(async move {
                let report = validate_plugin(ValidatePluginInput {
                    files: overlay.clone(),
                    label: None,
                    signal: signal.clone(),
                })
                .await?;
                let mut notes: Vec<ConversionNote> = report
                    .issues
                    .into_iter()
                    .filter(|found| found.severity == Severity::Error)
                    .map(|found| {
                        let message = format!("claude plugin validate: {}", found.message);
                        stop(found.file, Some(found.path), message)
                    })
                    .collect();
                let loaded_plugin = load_plugin(plugin_input(overlay, signal)).await?;
                notes.extend(claude_code_extras(loaded_plugin.plugin.as_ref()));
                Ok(notes)
            })
        };
    judged(&input, converted, judge).await
}

/// One strategy per source form (K1): `claude-code`.
async fn convert_claude_code(input: ConvertPackageInput) -> Result<Conversion, PortFailure> {
    let (files, signal) = (&input.files, input.signal.clone());
    let loaded = load_plugin(plugin_input(files.clone(), signal.clone())).await?;
    let Some(plugin) = loaded.plugin.as_ref() else {
        return Ok(load_stops(PluginForm::Core, &loaded.issues));
    };
    let mods = declares_modules(files, signal.as_ref()).await?;
    let options = ClaudeCodeToCoreOptions {
        hook_adapter: input.hook_adapter,
        mods: Some(mods),
    };
    let converted = to_js_value(plugin)
        .map_err(|problem| problem.to_string())
        .and_then(|source| claude_code_to_core(&source, options));
    let converted = match converted {
        Ok(converted) => converted,
        // A plugin `loadPlugin` gave always reads as one; this answers a bug rather than panic.
        Err(why) => {
            let note = stop(".claude-plugin/plugin.json".to_owned(), None, why);
            return Ok(conversion(
                form_name(PluginForm::Core),
                Vec::new(),
                vec![note],
                None,
            ));
        }
    };
    let judge =
        move |overlay: Files| -> BoxFuture<'static, Result<Vec<ConversionNote>, PortFailure>> {
            Box::pin(core_output_problems(overlay, signal))
        };
    judged(
        &input,
        with_notes(converted, skipped(&loaded.issues)),
        judge,
    )
    .await
}

/// `loadPlugin({ files, ...(signal && { signal }) })`.
const fn plugin_input(files: Files, signal: Option<Signal>) -> LoadPluginInput {
    LoadPluginInput {
        files,
        fallback_name: None,
        bundles: None,
        platform: None,
        roots: None,
        entry: None,
        client_version: None,
        local_folder: None,
        signal,
    }
}

/// The conversion, stopped by a file it would overwrite or by what the target makes of its output.
async fn judged(
    input: &ConvertPackageInput,
    converted: Conversion,
    judge: impl FnOnce(Files) -> BoxFuture<'static, Result<Vec<ConversionNote>, PortFailure>>,
) -> Result<Conversion, PortFailure> {
    if converted.stopped {
        return Ok(converted);
    }
    let (files, signal) = (&input.files, input.signal.as_ref());
    let present = promise_all(
        converted
            .files
            .iter()
            .map(|file| files.exists(&file.path, signal))
            .collect(),
    )
    .await;
    let occupied: Vec<ConversionNote> = converted
        .files
        .iter()
        .zip(present)
        .filter(|(_, present)| *present)
        .map(|(file, _)| {
            stop(
                file.path.clone(),
                None,
                "the file is already there, and a converter never overwrites".to_owned(),
            )
        })
        .collect();
    let notes = if occupied.is_empty() {
        let overlay = overlay_files(files.clone(), &converted.files);
        judge(Files(Arc::new(overlay))).await?
    } else {
        occupied
    };
    let mut all = converted.notes;
    all.extend(notes);
    Ok(conversion(
        converted.to,
        converted.files,
        all,
        converted.runtime,
    ))
}
