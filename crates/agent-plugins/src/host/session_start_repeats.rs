//! Ported from `src/host/session-start-repeats.ts` at sha256:dcf4eda12d44, held to its vectors.
//!
//! The repeat check of async `SessionStart` hooks (hooks.md, "Limitations"; Agent Plugins Extended
//! §7.3.3 item 7): the hook runs every time the event fires, and its output is skipped when its
//! `additionalContext` and `systemMessage` equal what Claude last received from that hook, unless a
//! synchronous `SessionStart` hook added text since. A compaction or `/clear` forgets what each
//! hook gave, so the first run after it delivers again.
//!
//! Judgment (spec/judgments.md): "what Claude last received" is the last delivery of that handler
//! the session handed on, and any text a synchronous `SessionStart` hook adds counts as "other
//! text".
//!
//! The outcome's background deliveries are futures: another event's go back as given, and a
//! `SessionStart`'s settle with the delivery passed through the check (`promise.then(pass)`), a
//! rejection kept.

use std::sync::{Arc, Mutex, PoisonError};

use indexmap::IndexMap;

use crate::hooks::verdict::interpret::Delivery;
use crate::hooks::verdict::types::BackgroundDelivery;
use crate::js::JsValue;
use crate::js::json_stringify::json_stringify;

/// The `SessionStart` sources after which every hook delivers again.
const FORGETS: [&str; 2] = ["compact", "clear"];

#[derive(Debug, Clone, PartialEq)]
struct Given {
    text: String,
    /// The count of synchronous additions when it was given.
    added: u64,
}

fn text_of(delivery: &BackgroundDelivery) -> String {
    let member = |value: &Option<String>| JsValue::String(value.clone().unwrap_or_default());
    json_stringify(&JsValue::Array(vec![
        member(&delivery.additional_context),
        member(&delivery.system_message),
    ]))
    .unwrap_or_default()
}

fn without_text(mut delivery: BackgroundDelivery) -> BackgroundDelivery {
    delivery.additional_context = None;
    delivery.system_message = None;
    delivery
}

#[derive(Debug, Default)]
struct Repeats {
    given: IndexMap<String, Given>,
    added: u64,
}

fn pass(state: &Mutex<Repeats>, delivery: BackgroundDelivery) -> BackgroundDelivery {
    if delivery.additional_context.is_none() && delivery.system_message.is_none() {
        return delivery;
    }
    let text = text_of(&delivery);
    let handler_id = delivery.handler_id.clone();
    let mut repeats = state.lock().unwrap_or_else(PoisonError::into_inner);
    let added = repeats.added;
    if repeats
        .given
        .get(&handler_id)
        .is_some_and(|last| last.text == text && last.added == added)
    {
        return without_text(delivery);
    }
    repeats.given.insert(handler_id, Given { text, added });
    delivery
}

/// The part of the outcome the check reads.
pub struct WatchedOutcome {
    /// The event.
    pub event: String,
    /// The background deliveries.
    pub background: Vec<Delivery>,
    /// The context the synchronous hooks added.
    pub additional_context: Vec<JsValue>,
    /// The messages the synchronous hooks added.
    pub system_messages: Vec<JsValue>,
}

/// The repeat check of one session.
#[derive(Debug, Default)]
pub struct SessionStartRepeats {
    state: Arc<Mutex<Repeats>>,
}

impl SessionStartRepeats {
    /// The background promises of one dispatch, with the repeats of a `SessionStart`'s emptied.
    pub fn watch(&self, outcome: WatchedOutcome, source: &JsValue) -> Vec<Delivery> {
        if outcome.event != "SessionStart" {
            return outcome.background;
        }
        {
            let mut repeats = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            if source
                .as_str()
                .is_some_and(|source| FORGETS.contains(&source))
            {
                repeats.given.clear();
            }
            if outcome.additional_context.len() + outcome.system_messages.len() > 0 {
                repeats.added += 1;
            }
        }
        outcome
            .background
            .into_iter()
            .map(|promise| -> Delivery {
                let state = Arc::clone(&self.state);
                Box::pin(async move { promise.await.map(|delivery| pass(&state, delivery)) })
            })
            .collect()
    }
}
