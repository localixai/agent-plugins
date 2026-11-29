//! Part of the port of `src/updates/claude-code-version-policy.ts`: switching the release channel.

use super::Channel;
use serde::{Deserialize, Serialize};

/// The `/config` choice when moving from `latest` to `stable`: allow the downgrade, or stay on the
/// current version.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(missing_docs, reason = "each variant is the answer of its name")]
pub enum DowngradeAnswer {
    Downgrade,
    Stay,
}

/// A channel picked in `/config`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelSwitch {
    /// The channel followed now; picking it again changes nothing.
    pub from: Channel,
    /// The channel picked.
    pub to: Channel,
    /// The running version.
    pub current_version: String,
    /// Needed to leave `latest` for `stable`; without it the switch asks.
    #[serde(default)]
    pub answer: Option<DowngradeAnswer>,
}

/// What the user settings change.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum SwitchPlan {
    /// The switch asks first.
    Ask {
        /// Always `downgrade-or-stay`.
        ask: &'static str,
    },
    /// What is written and removed.
    Change {
        /// What is written.
        set: SwitchSet,
        /// What is removed.
        remove: Vec<&'static str>,
    },
}

/// The keys a switch writes.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchSet {
    /// Always `stable`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_updates_channel: Option<Channel>,
    /// The version stayed on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum_version: Option<String>,
}

pub(super) fn change(set: SwitchSet, remove: Vec<&'static str>) -> SwitchPlan {
    SwitchPlan::Change { set, remove }
}

/// Judgment (spec/judgments.md): choosing the channel already followed writes nothing and asks nothing.
pub(super) fn no_change() -> SwitchPlan {
    change(SwitchSet::default(), vec![])
}

pub(super) fn to_stable(answer: DowngradeAnswer, current: &str) -> SwitchPlan {
    let stable = Some(Channel::Stable);
    match answer {
        DowngradeAnswer::Downgrade => change(
            SwitchSet {
                auto_updates_channel: stable,
                minimum_version: None,
            },
            vec![],
        ),
        DowngradeAnswer::Stay => change(
            SwitchSet {
                auto_updates_channel: stable,
                minimum_version: Some(current.to_owned()),
            },
            vec![],
        ),
    }
}

pub(super) fn switch(request: &ChannelSwitch) -> SwitchPlan {
    match request.to {
        Channel::Stable => match request.answer {
            None => SwitchPlan::Ask {
                ask: "downgrade-or-stay",
            },
            Some(answer) => to_stable(answer, &request.current_version),
        },
        Channel::Latest => change(
            SwitchSet::default(),
            vec!["autoUpdatesChannel", "minimumVersion"],
        ),
    }
}

/// What the user settings change when the channel is picked under **Auto-update channel** in
/// `/config`: "stable" is written (asking first about the downgrade, and staying sets
/// `minimumVersion`); switching back to latest removes the key and clears `minimumVersion`. Only
/// "from `latest` to `stable`" asks.
#[must_use]
pub fn channel_switch(request: &ChannelSwitch) -> SwitchPlan {
    if request.from == request.to {
        no_change()
    } else {
        switch(request)
    }
}
