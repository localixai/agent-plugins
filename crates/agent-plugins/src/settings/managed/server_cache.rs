//! Ported from `src/settings/managed/server-cache.ts` at sha256:f692a9c6370c, held to its vectors.
//!
//! The server-managed cache at startup (spec §14.3.2): "The cache expires 24 hours after the last
//! successful fetch: a startup fetch that fails before then applies the cache, with a warning ...
//! that the cached policy is in effect; one that fails after then starts without server-managed
//! settings, the warning saying no remote policy applies, unless `forceRemoteSettingsRefresh` makes
//! the client exit." Pure over what the host keeps: the cached payload and when it was fetched.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::js::JsValue;

/// How long a cached payload applies after the fetch that wrote it.
pub const SERVER_CACHE_LIFETIME_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

/// The cached payload and the time of the successful fetch that wrote it, in epoch milliseconds.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCache {
    /// The cached settings.
    pub settings: JsValue,
    /// When they were fetched.
    pub fetched_at: f64,
}

/// What the startup fetch knows.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedFetchFacts {
    /// The time of the startup fetch, in epoch milliseconds (the host's `Clock`).
    pub now: f64,
    /// Some admin source sets `forceRemoteSettingsRefresh` (`ManagedComposition.forceRemoteRefresh`).
    #[serde(default)]
    pub force_remote_settings_refresh: Option<bool>,
}

/// What a failed startup fetch leaves: the cached settings and `policy: 'cached'`, or no
/// server-managed settings and `policy: 'none'` (the text of `remoteManagedSettingsFailed`), or an
/// exit. Judgment (spec/judgments.md): the cache applies while less than 24 hours have passed; at
/// exactly 24 hours it has expired.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
pub enum FailedFetchStart {
    /// The session starts.
    Starts {
        /// The cached settings, when they apply.
        #[serde(skip_serializing_if = "Option::is_none")]
        settings: Option<JsValue>,
        /// `cached` or `none`.
        policy: &'static str,
    },
    /// Claude Code exits.
    Exits,
}

/// What a failed startup fetch leaves.
#[must_use]
pub fn startup_on_failed_fetch(
    cache: Option<ServerCache>,
    facts: FailedFetchFacts,
) -> FailedFetchStart {
    if facts.force_remote_settings_refresh == Some(true) {
        return FailedFetchStart::Exits;
    }
    match cache {
        Some(cache) if facts.now - cache.fetched_at < SERVER_CACHE_LIFETIME_MS => {
            FailedFetchStart::Starts {
                settings: Some(cache.settings),
                policy: "cached",
            }
        }
        _ => FailedFetchStart::Starts {
            settings: None,
            policy: "none",
        },
    }
}

type Env = IndexMap<String, Option<String>>;

/// Where the proxy of the fetch can come from (spec §14.3.2 item 4).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchProxySources {
    /// The `env` of the endpoint-managed source (2.1.223 and later).
    #[serde(default)]
    pub endpoint_env: Option<Env>,
    /// The `env` of user settings.
    #[serde(default)]
    pub user_env: Option<Env>,
    /// The environment Claude Code was launched with.
    #[serde(default)]
    pub launch_env: Option<Env>,
}

/// The proxy the server-managed fetch goes through: `HTTPS_PROXY`, never `ALL_PROXY` alone.
/// Judgment (spec/judgments.md): the endpoint-managed value first, then user settings (a settings
/// `env` value replaces the shell's, §12.7.4), then the launch environment; an empty value is unset.
#[must_use]
pub fn server_fetch_proxy(sources: &FetchProxySources) -> Option<String> {
    [
        &sources.endpoint_env,
        &sources.user_env,
        &sources.launch_env,
    ]
    .into_iter()
    .filter_map(|env| env.as_ref()?.get("HTTPS_PROXY")?.clone())
    .find(|value| !value.is_empty())
}

crate::registry::exports! {
    "settings/managed/server-cache" {
        "SERVER_CACHE_LIFETIME_MS" => ok || SERVER_CACHE_LIFETIME_MS;
        "startupOnFailedFetch" => ok |cache: Option<ServerCache>, facts: FailedFetchFacts|
            startup_on_failed_fetch(cache, facts);
        "serverFetchProxy" => ok |sources: FetchProxySources| server_fetch_proxy(&sources);
    }
}
