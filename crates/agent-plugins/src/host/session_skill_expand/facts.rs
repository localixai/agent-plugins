//! The session's facts a skill's expansion reads: the managed permission lock, the shell policy and
//! the `session` of the request (the plugin's id, configuration and source, the host's shell paths
//! and arguments).

use std::sync::Arc;

use super::super::state::HostState;
use crate::js::JsValue;
use crate::loading::resolve::substitute::ShellPaths;
use crate::settings::layers::PolicyScope;
use crate::settings::managed::parent::effective_view;
use crate::settings::skills::shell::{ShellOrigin, ShellVerdict, shell_verdict};
use crate::skills::expand_policy::SkillPluginSource;
use crate::skills::expand_shell::ExpandSession;
use crate::skills::shell_arguments::ShellArguments;

/// `allowManagedPermissionRulesOnly` (settings-reference.md; Scope: Managed, Boolean): when managed
/// settings set it, a skill's `allowed-tools` from a project, personal, synced or skills-directory
/// source is ignored (skills.md, "When only managed permission rules apply"). Judgment: only a managed
/// layer counts, the parent settings of an embedding host do not (spec/judgments.md).
pub(super) fn managed_permission_rules_only(state: &HostState) -> bool {
    state.view.layers().iter().any(|layer| {
        layer.scope == PolicyScope::Managed
            && layer
                .settings
                .as_object()
                .and_then(|settings| settings.get("allowManagedPermissionRulesOnly"))
                == Some(&JsValue::Bool(true))
    })
}

/// `disableSkillShellExecution` as the settings in force give it for a plugin's skill.
pub(super) fn shell_disabled(state: &HostState) -> bool {
    let view = Arc::clone(&state.view);
    let effective = effective_view(view, &state.parent);
    !matches!(
        shell_verdict(&*effective, ShellOrigin::Plugin),
        ShellVerdict::Run
    )
}

/// `value` read as `T`, `None` for `undefined` or a value that does not read.
pub(super) fn read<T: serde::de::DeserializeOwned>(value: &JsValue) -> Option<T> {
    (!value.is_undefined())
        .then(|| T::deserialize(value.clone()).ok())
        .flatten()
}

/// Folder skills have no plugin substitutions; plugin skills retain their configuration. The host's
/// one `shellPaths` sets how a `!` command writes its paths for the shell, its `shellArguments` how
/// it receives the arguments.
pub(super) fn skill_session(
    state: &HostState,
    plugin: Option<&str>,
    windows: bool,
) -> ExpandSession {
    let shared = ExpandSession {
        windows: Some(windows),
        shell_paths: read::<ShellPaths>(&state.options.shell_paths),
        shell_arguments: read::<ShellArguments>(&state.options.shell_arguments),
        ..ExpandSession::default()
    };
    let Some(active) = plugin.and_then(|id| state.active.iter().find(|each| each.id() == id))
    else {
        return shared;
    };
    ExpandSession {
        plugin_id: Some(active.id().to_owned()),
        user_config: Some(active.user_config.clone()),
        plugin_source: read::<SkillPluginSource>(&active.entry.source),
        ..shared
    }
}
