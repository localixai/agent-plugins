//! Part of the port of `src/settings/managed/admin-source.ts`: an unreadable source's verdict and
//! issue.

use super::UnreadableCause;
use crate::format::issues::{PluginIssue, error, warning};
use serde::{Deserialize, Serialize};

/// What a failure to read a source costs, when no admin source supplies a policy (managed-settings.md, errors.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnreadableVerdict {
    /// Claude Code exits at startup.
    pub exits: bool,
    /// `/status` and `claude doctor` record it, and a `-p` run prints it to stderr.
    pub recorded: bool,
    /// The message.
    pub message: String,
}

pub(super) const UNREADABLE_EXIT: [&str; 3] = [
    "Unable to read managed policy settings.",
    "This machine may require organization login enforcement, but the policy file failed to load.",
    "Contact your administrator.",
];

/// What each cause comes to: the operating system's denial starts the session without the source; any other failure exits.
pub(super) fn unreadable_verdict_of(cause: UnreadableCause, detail: &str) -> UnreadableVerdict {
    match cause {
        UnreadableCause::Denied => UnreadableVerdict {
            exits: false,
            recorded: true,
            message: format!(
                "{detail}: the operating system denied the read, so this session starts without that source's policies"
            ),
        },
        UnreadableCause::Failed => UnreadableVerdict {
            exits: true,
            recorded: true,
            message: format!("{}\n\nDetail: {detail}", UNREADABLE_EXIT.join("\n")),
        },
    }
}

/// A cause that exits outranks one that starts the session without the source: the stricter outcome wins.
pub(super) const fn cause_rank(cause: UnreadableCause) -> u8 {
    match cause {
        UnreadableCause::Denied => 0,
        UnreadableCause::Failed => 1,
    }
}

/// The stricter of two causes, `a` on a tie.
#[must_use]
pub const fn harsher_cause(a: UnreadableCause, b: UnreadableCause) -> UnreadableCause {
    if cause_rank(b) > cause_rank(a) { b } else { a }
}

/// An issue about a failed read, an error where the cause exits and a warning where it does not.
#[must_use]
pub fn unreadable_issue(cause: UnreadableCause, path: &str, message: &str) -> PluginIssue {
    match cause {
        UnreadableCause::Denied => warning(path, message),
        UnreadableCause::Failed => error(path, message),
    }
}

/// The verdict on a source that could not be read.
#[must_use]
pub fn unreadable_verdict(cause: UnreadableCause, source: &str, reason: &str) -> UnreadableVerdict {
    unreadable_verdict_of(cause, &format!("{source}: {reason}"))
}

/// The issue of a verdict, an error when it stops Claude Code.
#[must_use]
pub fn verdict_issue(verdict: &UnreadableVerdict, path: &str) -> PluginIssue {
    if verdict.exits {
        error(path, &verdict.message)
    } else {
        warning(path, &verdict.message)
    }
}
