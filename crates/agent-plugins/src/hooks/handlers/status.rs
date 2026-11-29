//! Ported from `src/hooks/handlers/status.ts` at sha256:2c7874949002, held to its vectors.
//!
//! `statusMessage` (hooks.md, "Common fields"): "Custom spinner message displayed while the hook
//! runs". Showing a spinner is the host's job; the kit tells it when a hook starts and with what
//! text.

use serde::{Deserialize, Serialize};

/// What the host is told when a hook starts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookStarted {
    /// The event.
    pub event: String,
    /// The handler's id.
    pub handler_id: String,
    /// Absent when the handler has none: the host shows its own label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
}

/// The part of the host's hook observer the run stage drives. A host that shows nothing leaves
/// `started` as it is.
pub trait StartObserver: Send + Sync {
    /// A hook starts.
    fn started(&self, info: &HookStarted) {
        let _ = info;
    }
}

/// The handler fields the announcement reads.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusFields {
    /// The spinner's text.
    #[serde(default)]
    pub status_message: Option<String>,
}

/// The registered handler fields the announcement reads.
#[derive(Clone, Debug, Deserialize)]
pub struct StartedEntry {
    /// The handler's id.
    pub id: String,
    /// The event.
    pub event: String,
    /// The handler.
    #[serde(default)]
    pub handler: StatusFields,
}

/// Calls one of the host's observer callbacks. A callback that throws is the host's fault and tells
/// the host nothing it can use mid-dispatch: it neither stops the hook nor rejects the dispatch, so
/// a sibling hook's block still reaches the outcome (judgment, spec/judgments.md). A Rust observer
/// does not throw: the call is made as it is.
pub fn observe(call: impl FnOnce()) {
    call();
}

/// Tells the observer that `entry` starts.
pub fn announce_start(observer: Option<&dyn StartObserver>, entry: &StartedEntry) {
    let Some(observer) = observer else {
        return;
    };
    let info = HookStarted {
        event: entry.event.clone(),
        handler_id: entry.id.clone(),
        status_message: entry.handler.status_message.clone(),
    };
    observe(|| observer.started(&info));
}

crate::registry::exports! {
    "hooks/handlers/status" {
        "announceStart" => ok |observer: crate::js::JsValue, entry: StartedEntry| {
            let _ = observer;
            announce_start(None, &entry);
        };
    }
}
