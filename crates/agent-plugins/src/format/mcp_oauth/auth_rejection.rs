//! Part of the port of `src/format/mcp-oauth.ts`: how a server's rejection of the authorization is
//! answered, and the recovery of a stored token.

use serde::{Deserialize, Serialize};

/// What a rejected request means for a server (mcp.md, "Authenticate with remote MCP servers").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAuthRejectionInput {
    /// The response's status.
    pub status: f64,
    /// A configured server, a claude.ai connector, or a connector delivered to a cloud session.
    pub source: McpAuthSource,
    /// An `Authorization` header configured in `headers` or produced by a `headersHelper`.
    pub authorization_configured: bool,
    /// For a connector: the 401 is claude.ai rejecting the session token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_token_rejected: Option<bool>,
}

/// Where a rejected server comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum McpAuthSource {
    /// A configured server.
    Server,
    /// A claude.ai connector.
    Connector,
    /// A connector delivered to a cloud session.
    CloudConnector,
}

/// What `/mcp` shows for a rejected server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum McpAuthState {
    /// It needs a sign-in.
    NeedsAuthentication,
    /// Its own credential failed.
    Failed,
    /// claude.ai rejected the session token.
    SessionTokenRejected,
    /// Reconnect it in claude.ai.
    ReconnectInClaudeAi,
    /// The status is no rejection.
    NotARejection,
}

/// "A remote server as needing authentication when it responds with `401 Unauthorized` or `403 Forbidden`".
pub(super) const REJECTING_STATUSES: [f64; 2] = [401.0, 403.0];

pub(super) const UNAUTHORIZED: f64 = 401.0;

pub(super) const fn signed_in_or_failed(authorization_configured: bool) -> McpAuthState {
    if authorization_configured {
        McpAuthState::Failed
    } else {
        McpAuthState::NeedsAuthentication
    }
}

/// `REACTIONS[input.source](input)`.
pub(super) fn reaction(input: &McpAuthRejectionInput) -> McpAuthState {
    match input.source {
        McpAuthSource::Server => signed_in_or_failed(input.authorization_configured),
        // "A `401` caused by claude.ai rejecting your session token": a `403` is flagged like any other.
        McpAuthSource::Connector => {
            if input.status == UNAUTHORIZED && input.session_token_rejected == Some(true) {
                return McpAuthState::SessionTokenRejected;
            }
            signed_in_or_failed(input.authorization_configured)
        }
        // The session's proxy authenticates with the authorization granted in claude.ai: no sign-in flow here.
        McpAuthSource::CloudConnector => McpAuthState::ReconnectInClaudeAi,
    }
}

/// What a rejected request means for a server.
#[must_use]
pub fn mcp_auth_rejection(input: &McpAuthRejectionInput) -> McpAuthState {
    if REJECTING_STATUSES.contains(&input.status) {
        reaction(input)
    } else {
        McpAuthState::NotARejection
    }
}

/// How a stored token rejected with 401 is recovered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredTokenRecovery {
    /// `refresh-and-retry` or `connect-without-token`.
    pub first: &'static str,
    /// When `/mcp` flags the server: the retry failed, or the connection without the token was rejected too.
    pub flagged_when: &'static str,
    /// "Its tools work while you're signed out, and the rejected token is deleted."
    pub deletes_rejected_token: bool,
}

/// The stored login `storedTokenRecovery` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredTokenLogin {
    /// Whether it has a refresh token.
    pub refresh_token: bool,
}

/// A stored OAuth token rejected with 401: "Your stored login has a refresh token" or not.
#[must_use]
pub const fn stored_token_recovery(login: StoredTokenLogin) -> StoredTokenRecovery {
    if login.refresh_token {
        StoredTokenRecovery {
            first: "refresh-and-retry",
            flagged_when: "retry-fails",
            deletes_rejected_token: false,
        }
    } else {
        StoredTokenRecovery {
            first: "connect-without-token",
            flagged_when: "connection-rejected",
            deletes_rejected_token: true,
        }
    }
}
