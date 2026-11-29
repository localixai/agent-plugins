//! Part of the port of `src/loading/load-plugin.ts`: `readComponents` and the plugin built of what
//! the readers gave, split out to keep the file short.

use serde::Deserialize;

use super::not_loaded;
use crate::format::issues::PluginIssue;
use crate::format::plugin_notes::PluginNote;
use crate::js::{JsObject, JsValue, promise_all_pair};
use crate::loading::channels::{ChannelManifest, channel_issues};
use crate::loading::command_debug::{CommandFile, command_directory_debug};
use crate::loading::component_readers::{COMPONENT_READERS, ReaderContext};
use crate::loading::load_notes::{EngineInput, load_notes};
use crate::loading::plugin_model::{LoadedPlugin, Plugin};
use crate::ports::PortFailure;

/// What the notes of a plugin that loaded come from: the manifest step's, and the engines check's
/// input.
pub(super) struct Noted<'a> {
    pub(super) step: Vec<PluginNote>,
    pub(super) engines: EngineInput<'a>,
}

/// Runs every reader over what discovery found, then builds the plugin of what they read.
pub(super) async fn read_plugin(
    context: ReaderContext,
    mut issues: Vec<PluginIssue>,
    noted: Noted<'_>,
) -> Result<LoadedPlugin, PortFailure> {
    let run = &COMPONENT_READERS;
    let first = promise_all_pair(
        promise_all_pair((run.skills)(&context), (run.commands)(&context)),
        promise_all_pair(
            (run.agents)(&context),
            promise_all_pair(
                (run.hooks)(&context),
                promise_all_pair((run.mcp_servers)(&context), (run.lsp_servers)(&context)),
            ),
        ),
    );
    let ((skills, commands), (agents, (hooks, (mcp_servers, lsp_servers)))) = first.await;
    let (skills, commands, agents) = (skills?, commands?, agents?);
    let (hooks, mcp_servers, lsp_servers) = (hooks?, mcp_servers?, lsp_servers?);
    let second = promise_all_pair(
        promise_all_pair((run.output_styles)(&context), (run.workflows)(&context)),
        promise_all_pair(
            (run.themes)(&context),
            promise_all_pair(
                (run.monitors)(&context),
                promise_all_pair((run.bin)(&context), (run.settings)(&context)),
            ),
        ),
    );
    let ((output_styles, workflows), (themes, (monitors, (bin, settings)))) = second.await;
    let (output_styles, workflows, themes) = (output_styles?, workflows?, themes?);
    let (monitors, bin, settings) = (monitors?, bin?, settings?);
    // A component failed so that the plugin does not load (oracle 2.1.319).
    let rejected = [hooks.rejects_plugin, mcp_servers.rejects_plugin].contains(&Some(true));
    issues.extend(context.discovered.issues.iter().cloned());
    for read in [
        &skills.issues,
        &commands.issues,
        &agents.issues,
        &hooks.issues,
        &mcp_servers.issues,
        &lsp_servers.issues,
        &output_styles.issues,
        &workflows.issues,
        &themes.issues,
        &monitors.issues,
        &bin.issues,
    ] {
        issues.extend(read.iter().cloned());
    }
    issues.extend(settings.issues);
    if rejected {
        return Ok(not_loaded(issues));
    }
    let manifest = &context.manifest;
    let user_config = manifest
        .get("userConfig")
        .filter(|value| !value.is_nullish());
    let channels = ChannelManifest::deserialize(manifest.clone()).ok();
    issues.extend(channel_issues(
        channels.as_ref(),
        &mcp_servers.value.servers,
    ));
    let listed: Vec<CommandFile> = commands
        .value
        .iter()
        .map(|file| CommandFile {
            path: file.path.clone(),
        })
        .collect();
    let debug = command_directory_debug(&context.text(), &listed).await;
    let notes = load_notes(manifest, &noted.step, &settings.value, noted.engines);
    let plugin = Plugin {
        name: context.plugin_name,
        manifest: context.manifest.clone(),
        skills: skills.value,
        commands: commands.value,
        agents: agents.value,
        hooks: hooks.value,
        mcp_servers: mcp_servers.value.servers,
        lsp_servers: lsp_servers.value,
        output_styles: output_styles.value,
        workflows: workflows.value,
        themes: themes.value,
        monitors: monitors.value,
        bin: bin.value.files,
        settings: settings.value,
        mcp_bundles: mcp_servers.value.bundles,
        user_config: user_config
            .cloned()
            .unwrap_or_else(|| JsValue::Object(JsObject::new())),
        has_bin: bin.value.present,
    };
    Ok(LoadedPlugin {
        plugin: Some(plugin),
        issues,
        debug: (!debug.is_empty()).then_some(debug),
        notes: (!notes.is_empty()).then_some(notes),
    })
}
