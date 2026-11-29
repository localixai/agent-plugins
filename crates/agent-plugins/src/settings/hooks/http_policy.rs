//! Ported from `src/settings/hooks/http-policy.ts` at sha256:e0eaa23e2142, held to its vectors.
//!
//! The two allowlists of HTTP hooks (spec §12.7.1, `allowedHttpHookUrls` and
//! `httpHookAllowedEnvVars`; Judgment J12.18): "defined in managed settings it covers the hooks of
//! managed settings, defined in any file it covers every other HTTP hook". A covered hook is
//! checked against the list merged across files, so a user entry can admit a managed hook's URL
//! once a managed list exists. A hook of a plugin force-enabled by managed settings is an other
//! hook.

use indexmap::IndexSet;
use serde::{Deserialize, Serialize};

use crate::js::JsValue;
use crate::settings::hooks::url_pattern::match_url_pattern;
use crate::settings::layers::PolicyScope;
use crate::settings::view::PolicyView;

/// Whether an HTTP hook runs, and which environment variables its headers may interpolate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum HttpHookVerdict {
    /// It runs.
    Run {
        /// Always `true`.
        run: bool,
        /// The variables its headers may interpolate.
        interpolate: Vec<String>,
    },
    /// It is blocked.
    Blocked {
        /// Always `false`.
        run: bool,
        /// Why.
        message: &'static str,
    },
}

/// Which hook asks: `managed` is a hook of managed settings; absent or `false`, any other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpHookOrigin {
    /// A hook of managed settings.
    #[serde(default)]
    pub managed: Option<bool>,
}

/// The merged lists that limit one kind of hook; a key that does not cover it is absent.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpHookLists {
    /// `allowedHttpHookUrls`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_urls: Option<JsValue>,
    /// `httpHookAllowedEnvVars`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_env_vars: Option<JsValue>,
}

/// Judgment (spec/judgments.md): the docs say "blocks the rest without running them" and give no
/// text. The message names the key and not the URL, which can carry a token.
const BLOCKED_MESSAGE: &str =
    "HTTP hook blocked: its URL matches no pattern in allowedHttpHookUrls, so the hook did not run";

fn unique(names: &[String]) -> IndexSet<&String> {
    names.iter().collect()
}

fn strings(value: Option<&JsValue>) -> Option<Vec<String>> {
    value.map(|value| {
        value
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// The merged list when it covers the hook: a managed hook only by a managed definition.
fn covering_list(view: &dyn PolicyView, key: &str, managed_hook: bool) -> Option<JsValue> {
    let merged = view.get(key);
    if merged.is_none() || !managed_hook {
        return merged;
    }
    if view
        .each_from_highest(key)
        .iter()
        .any(|holder| holder.scope == PolicyScope::Managed)
    {
        merged
    } else {
        None
    }
}

/// The lists that cover the hooks of managed settings, or every other hook (J12.18).
pub fn http_hook_lists(view: &dyn PolicyView, hook: HttpHookOrigin) -> HttpHookLists {
    let managed_hook = hook.managed.unwrap_or(false);
    let urls = covering_list(view, "allowedHttpHookUrls", managed_hook);
    let variables = covering_list(view, "httpHookAllowedEnvVars", managed_hook);
    HttpHookLists {
        allowed_urls: urls,
        allowed_env_vars: variables,
    }
}

/// The lists of the view, read once for each kind of hook: `http_hook_lists` of a managed hook and
/// of any other.
#[derive(Debug)]
pub struct HttpHookUrlPolicy {
    other: HttpHookLists,
    managed: HttpHookLists,
}

impl HttpHookUrlPolicy {
    /// Whether an HTTP hook runs, and which environment variables its headers may interpolate.
    /// `hook_allowed_env_vars` is the hook's own `allowedEnvVars`.
    #[must_use]
    pub fn check(
        &self,
        url: &str,
        hook_allowed_env_vars: &[String],
        hook: Option<HttpHookOrigin>,
    ) -> HttpHookVerdict {
        let lists = if hook.unwrap_or_default().managed.unwrap_or(false) {
            &self.managed
        } else {
            &self.other
        };
        let allowed_urls = strings(lists.allowed_urls.as_ref());
        let allowed_env_vars = strings(lists.allowed_env_vars.as_ref());
        if let Some(allowed_urls) = &allowed_urls
            && !allowed_urls
                .iter()
                .any(|pattern| match_url_pattern(pattern, url))
        {
            return HttpHookVerdict::Blocked {
                run: false,
                message: BLOCKED_MESSAGE,
            };
        }
        // A covered hook can use a variable only if both its own list and the key name it.
        let interpolate = unique(hook_allowed_env_vars)
            .into_iter()
            .filter(|name| {
                allowed_env_vars
                    .as_ref()
                    .is_none_or(|variables| variables.contains(*name))
            })
            .cloned()
            .collect();
        HttpHookVerdict::Run {
            run: true,
            interpolate,
        }
    }
}

/// The policy over `view`.
pub fn create_http_hook_policy(view: &dyn PolicyView) -> HttpHookUrlPolicy {
    HttpHookUrlPolicy {
        other: http_hook_lists(view, HttpHookOrigin::default()),
        managed: http_hook_lists(
            view,
            HttpHookOrigin {
                managed: Some(true),
            },
        ),
    }
}
