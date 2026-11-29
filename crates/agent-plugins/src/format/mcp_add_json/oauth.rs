//! Part of the port of `src/format/mcp-add-json.ts`: the OAuth block: its port, its secret and how
//! it settles.

use super::{McpAddOptions, McpSecretRequest, PORT_VARIABLE, SECRET_VARIABLE, path_of};
use crate::format::issues::Severity;
use crate::format::issues::{PluginIssue, warning};
use crate::format::mcp_config::signs_in_with_oauth;
use crate::format::mcp_env::EnvLookup;
use crate::format::mcp_oauth::McpOAuthRead;
use crate::format::mcp_oauth::read_mcp_oauth;
use crate::js::{JsObject, JsValue, number};

/// A port written the way a redirect URI carries it. Judgment: anything else is no port.
pub(super) fn port_of(text: Option<&str>) -> Option<f64> {
    let text = text.filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))?;
    let port = number(text);
    (1.0..=65535.0).contains(&port).then_some(port)
}

pub(super) fn without_oauth(entry: &JsObject) -> JsObject {
    entry
        .iter()
        .filter(|(key, _)| *key != "oauth")
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

pub(super) const NO_OAUTH: &str = "OAuth works with HTTP and SSE servers only: the oauth block and the OAuth flags have no effect on this server";

/// `--client-secret` asks for the secret; `MCP_CLIENT_SECRET` answers the prompt when it is set.
pub(super) fn secret_of(
    options: &McpAddOptions,
    lookup: &dyn EnvLookup,
) -> Option<McpSecretRequest> {
    if options.client_secret != Some(true) {
        return None;
    }
    Some(match lookup.lookup(SECRET_VARIABLE) {
        None => McpSecretRequest::Prompt,
        Some(value) if value.is_empty() => McpSecretRequest::Prompt,
        Some(value) => McpSecretRequest::Environment { value },
    })
}

/// The block, with `MCP_OAUTH_CALLBACK_PORT` filled in when the block names no port.
pub(super) fn with_environment_port(
    block: &McpOAuthRead,
    lookup: &dyn EnvLookup,
) -> Option<JsObject> {
    let env_port = port_of(lookup.lookup(PORT_VARIABLE).as_deref());
    let unusable = block.issues.iter().any(|f| f.severity == Severity::Error);
    let named = block
        .oauth
        .as_ref()
        .and_then(|oauth| oauth.get("callbackPort"))
        .is_some_and(|port| !port.is_undefined());
    let port = if named { None } else { env_port };
    match port {
        Some(port) if !unusable => {
            let mut oauth = block.oauth.clone().unwrap_or_default();
            oauth.insert("callbackPort".to_owned(), JsValue::Number(port));
            Some(oauth)
        }
        _ => block.oauth.clone(),
    }
}

/// What an OAuth-bearing add means for one server.
pub(super) struct OAuthSettled {
    pub(super) oauth: Option<JsObject>,
    pub(super) secret: Option<McpSecretRequest>,
    pub(super) issues: Vec<PluginIssue>,
}

/// What an OAuth-bearing add means for one server, once its entry has been read.
pub(super) fn oauth_of(
    name: &str,
    entry: &JsObject,
    server: &JsValue,
    options: &McpAddOptions,
    lookup: &dyn EnvLookup,
) -> OAuthSettled {
    let path = path_of(name);
    let written = entry.get("oauth").unwrap_or(&JsValue::Undefined);
    if !signs_in_with_oauth(server) {
        let asked = !written.is_undefined() || options.client_secret == Some(true);
        let issues = if asked {
            vec![warning(
                &path,
                &format!("MCP server \"{name}\": {NO_OAUTH}"),
            )]
        } else {
            Vec::new()
        };
        return OAuthSettled {
            oauth: None,
            secret: None,
            issues,
        };
    }
    let block = read_mcp_oauth(name, written, &path);
    OAuthSettled {
        oauth: with_environment_port(&block, lookup),
        secret: secret_of(options, lookup),
        issues: block.issues,
    }
}
