//! Ported from `src/agents/workflow/usage-limit.ts` at sha256:0c90ee219f00, held to its vectors.
//!
//! When a run hits your usage limit (workflows.md, "When a run hits your usage limit"; §11.9): the run
//! pauses instead of failing the agent, when all of the conditions hold; when one does not, the
//! affected agent fails, and the run is finished by relaunching it after the reset (§11.8, a saved
//! `failed-at-limit` agent). Pure over facts the host holds.

use serde::{Deserialize, Serialize};

/// The kinds of session a run can be in. `interactive` is an interactive terminal session;
/// `desktop-code-tab` a local session started in the desktop app's Code tab; `desktop-other` a
/// desktop session that is not one (SSH, WSL, Dispatch, a scheduled task, one started from Remote
/// Control or through a corporate launcher).
pub const SESSION_KINDS: [SessionKind; 7] = [
    SessionKind::Interactive,
    SessionKind::DesktopCodeTab,
    SessionKind::DesktopOther,
    SessionKind::NonInteractive,
    SessionKind::Background,
    SessionKind::RemoteControl,
    SessionKind::AgentTeamTeammate,
];

/// One of `SESSION_KINDS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SessionKind {
    /// A person at the terminal.
    Interactive,
    /// A local session started in the desktop app's Code tab.
    DesktopCodeTab,
    /// A desktop session that is not one.
    DesktopOther,
    /// `claude -p` or the Agent SDK.
    NonInteractive,
    /// A background session.
    Background,
    /// Remote Control.
    RemoteControl,
    /// An agent team teammate.
    AgentTeamTeammate,
}

/// §11.9 item 1: only an interactive terminal session or a local Code tab session pauses.
const fn session_pauses(kind: SessionKind) -> bool {
    match kind {
        SessionKind::Interactive | SessionKind::DesktopCodeTab => true,
        SessionKind::DesktopOther
        | SessionKind::NonInteractive
        | SessionKind::Background
        | SessionKind::RemoteControl
        | SessionKind::AgentTeamTeammate => false,
    }
}

/// The Code tab, whose own rules are item 1's traffic switch and item 3's auto-continue choice.
const fn code_tab(kind: SessionKind) -> bool {
    match kind {
        SessionKind::DesktopCodeTab => true,
        SessionKind::Interactive
        | SessionKind::DesktopOther
        | SessionKind::NonInteractive
        | SessionKind::Background
        | SessionKind::RemoteControl
        | SessionKind::AgentTeamTeammate => false,
    }
}

/// The reasons the run does not wait.
pub const NO_WAIT_CAUSES: [NoWaitCause; 9] = [
    NoWaitCause::SessionNotInteractive,
    NoWaitCause::NoSubscription,
    NoWaitCause::UsageBasedBilling,
    NoWaitCause::NonessentialTrafficOff,
    NoWaitCause::AutoContinueOff,
    NoWaitCause::CodeTabAutoContinueOff,
    NoWaitCause::ResetTooFar,
    NoWaitCause::WaitedTwice,
    NoWaitCause::OldRelease,
];

/// One of `NO_WAIT_CAUSES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoWaitCause {
    /// The session is not interactive.
    SessionNotInteractive,
    /// Not signed in with a subscription.
    NoSubscription,
    /// The subscription has usage-based billing.
    UsageBasedBilling,
    /// `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` is set in a Code tab session.
    NonessentialTrafficOff,
    /// `autoContinueAtUsageLimit` is off.
    AutoContinueOff,
    /// The Code tab's session-limit card turned auto-continue off.
    CodeTabAutoContinueOff,
    /// The limit resets in more than a day.
    ResetTooFar,
    /// The run already waited twice.
    WaitedTwice,
    /// The release has no wait.
    OldRelease,
}

/// A day, in milliseconds: "The limit resets within 24 hours".
const DAY_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

/// "The run hasn't already waited twice. When it hits the limit a third time, the agent fails."
const MAX_USAGE_WAITS: f64 = 2.0;

/// What the host knows when a run hits the limit.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageLimitFacts {
    /// The kind of session.
    pub session: SessionKind,
    /// Signed in with a claude.ai subscription.
    pub subscription: bool,
    /// The subscription has usage-based billing: the run does not pause (§11.9 item 1).
    #[serde(default)]
    pub usage_based_billing: Option<bool>,
    /// `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` is set: a Code tab session does not pause.
    #[serde(default)]
    pub nonessential_traffic_disabled: Option<bool>,
    /// `autoContinueAtUsageLimit` is on.
    pub auto_continue: bool,
    /// The Code tab's session-limit card leaves auto-continue on (the default; item 3).
    #[serde(default)]
    pub code_tab_auto_continue: Option<bool>,
    /// Managed settings set `autoContinueAtUsageLimit` to `true`, over the Code tab's choice.
    #[serde(default)]
    pub managed_auto_continue: Option<bool>,
    /// Milliseconds until the limit resets. A weekly limit can reset further out.
    pub ms_until_reset: f64,
    /// How many times the run has already waited.
    pub waits_so_far: f64,
    /// The release has the wait (Claude Code v2.1.271 or later); "on earlier versions, the affected agents fail".
    pub release_has_wait: bool,
}

/// Whether the run waits, or the agent fails and why.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum UsageLimitDecision {
    /// The agents that hit the limit wait for the reset, and "no new agents start" while it lasts.
    Pauses {
        /// Always true.
        pauses: bool,
        /// Shown on the progress line and in the `/workflows` header.
        #[serde(rename = "msUntilReset")]
        ms_until_reset: f64,
    },
    /// The agent that hit the limit fails.
    Fails {
        /// Always false.
        pauses: bool,
        /// Always true.
        #[serde(rename = "failsAgent")]
        fails_agent: bool,
        /// Why it does not wait.
        causes: Vec<NoWaitCause>,
    },
}

fn condition(cause: NoWaitCause, facts: &UsageLimitFacts) -> bool {
    match cause {
        NoWaitCause::SessionNotInteractive => !session_pauses(facts.session),
        NoWaitCause::NoSubscription => !facts.subscription,
        NoWaitCause::UsageBasedBilling => facts.usage_based_billing == Some(true),
        NoWaitCause::NonessentialTrafficOff => {
            code_tab(facts.session) && facts.nonessential_traffic_disabled == Some(true)
        }
        NoWaitCause::AutoContinueOff => !facts.auto_continue,
        NoWaitCause::CodeTabAutoContinueOff => {
            code_tab(facts.session)
                && facts.code_tab_auto_continue == Some(false)
                && facts.managed_auto_continue != Some(true)
        }
        NoWaitCause::ResetTooFar => facts.ms_until_reset > DAY_MS,
        NoWaitCause::WaitedTwice => facts.waits_so_far >= MAX_USAGE_WAITS,
        NoWaitCause::OldRelease => !facts.release_has_wait,
    }
}

/// Whether the run waits for the reset or the agent that hit the limit fails. Asked again during a
/// wait with the current facts: "If you turn \[`autoContinueAtUsageLimit`\] off during a wait, the wait
/// ends and the waiting agents fail."
#[must_use]
pub fn usage_limit_decision(facts: &UsageLimitFacts) -> UsageLimitDecision {
    let causes: Vec<NoWaitCause> = NO_WAIT_CAUSES
        .into_iter()
        .filter(|cause| condition(*cause, facts))
        .collect();
    if causes.is_empty() {
        UsageLimitDecision::Pauses {
            pauses: true,
            ms_until_reset: facts.ms_until_reset,
        }
    } else {
        UsageLimitDecision::Fails {
            pauses: false,
            fails_agent: true,
            causes,
        }
    }
}

crate::registry::exports! {
    "agents/workflow/usage-limit" {
        "SESSION_KINDS" => ok || SESSION_KINDS;
        "NO_WAIT_CAUSES" => ok || NO_WAIT_CAUSES;
        "usageLimitDecision" => ok |facts: UsageLimitFacts| usage_limit_decision(&facts);
    }
}
