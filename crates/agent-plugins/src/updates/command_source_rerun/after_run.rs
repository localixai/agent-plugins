//! Part of the port of `src/updates/command-source-rerun.ts`: what follows a command's run.

use serde::{Deserialize, Serialize};

/// What a finished run leaves to do with the version it produced.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    /// The version `installed_plugins.json` records; none for a plugin never installed.
    #[serde(default)]
    pub installed_version: Option<String>,
    /// The version the hash of the command's output gives (`resolvePluginVersion`).
    pub computed_version: String,
    /// A running interactive session exists to reload into.
    pub interactive: bool,
    /// Reloading in place "would invalidate the session's prompt cache".
    pub reload_invalidates_prompt_cache: bool,
}

/// What follows a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FollowUp {
    /// Nothing.
    Nothing,
    /// Reload in place.
    Reload,
    /// Ask for `/reload-plugins`.
    AskReloadPlugins,
    /// At the next launch.
    NextLaunch,
}

/// What a finished run leaves to do: an install of the new version and its follow-up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AfterRun {
    /// Whether the new version is installed.
    pub install: bool,
    /// What follows.
    pub follow_up: FollowUp,
    /// "You see a notification that the plugin was reloaded." The reload switches what
    /// `/reload-plugins` switches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<&'static str>,
}

/// The state of the session a run finished in.
#[derive(Clone, Copy)]
pub(super) enum SessionState {
    InteractiveCacheSafe,
    InteractiveCacheCost,
    NotInteractive,
}

/// The follow-up of an installed new version, by the state of the session (`FOLLOW_UP`).
pub(super) const fn follow_up(state: SessionState) -> AfterRun {
    match state {
        SessionState::InteractiveCacheSafe => AfterRun {
            install: true,
            follow_up: FollowUp::Reload,
            notice: Some("plugin-reloaded"),
        },
        SessionState::InteractiveCacheCost => AfterRun {
            install: true,
            follow_up: FollowUp::AskReloadPlugins,
            notice: None,
        },
        SessionState::NotInteractive => AfterRun {
            install: true,
            follow_up: FollowUp::NextLaunch,
            notice: None,
        },
    }
}

pub(super) const fn session_state(result: &RunResult) -> SessionState {
    if !result.interactive {
        return SessionState::NotInteractive;
    }
    if result.reload_invalidates_prompt_cache {
        SessionState::InteractiveCacheCost
    } else {
        SessionState::InteractiveCacheSafe
    }
}
