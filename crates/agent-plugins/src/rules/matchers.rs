//! Ported from `src/rules/matchers.ts` at sha256:240305183cbc, held to its vectors.

use crate::rules::bash::bash::match_bash_rule;
use crate::rules::bash::powershell::match_power_shell_rule;
use crate::rules::path::file_rules::match_file_rule;
use crate::rules::restricts::restricts;
use crate::rules::target::agent::match_agent_rule;
use crate::rules::target::domain::match_web_fetch_rule;
use crate::rules::target::skill::match_skill_rule;
use crate::rules::tools::rule_formats::RuleFormatId;
use crate::rules::types::{MatchContext, PermissionRule, PreparedCall};

/// Matches the text or domain specifier of one rule against one call. A rule reaches its matcher
/// only after its tool name matched and it is neither bare nor a parameter rule, so the matcher
/// reads `rule.specifier` and the call's input, and decides by `rule.behavior` where the docs
/// differ (an allow rule needs every Bash subcommand covered, a deny or ask rule any). The `Err`
/// is what the matcher throws (a path pattern too large for a regular expression).
pub type SpecifierMatcher =
    fn(&PermissionRule, &PreparedCall, &MatchContext) -> Result<bool, String>;

/// What an unwritten matcher answers: it fails on the safe side. An allow rule that matches
/// nothing approves nothing; a deny or ask rule covers every call of its tool until the real
/// matcher exists.
#[expect(
    clippy::unnecessary_wraps,
    reason = "an entry of the table, so it has the signature every matcher has"
)]
fn fails_closed(
    rule: &PermissionRule,
    _call: &PreparedCall,
    _ctx: &MatchContext,
) -> Result<bool, String> {
    Ok(restricts(rule.behavior))
}

/// `SPECIFIER_MATCHERS[format]`.
#[must_use]
pub fn specifier_matcher(format: RuleFormatId) -> SpecifierMatcher {
    match format {
        RuleFormatId::Command => |rule, call, ctx| Ok(match_bash_rule(rule, call, ctx)),
        RuleFormatId::PowershellCommand => {
            |rule, call, ctx| Ok(match_power_shell_rule(rule, call, ctx))
        }
        RuleFormatId::ReadPath | RuleFormatId::EditPath => match_file_rule,
        RuleFormatId::SkillName => |rule, call, _| Ok(match_skill_rule(rule, call)),
        RuleFormatId::SubagentType => |rule, call, _| Ok(match_agent_rule(rule, call)),
        RuleFormatId::Domain => |rule, call, _| Ok(match_web_fetch_rule(rule, call)),
        RuleFormatId::Bare => fails_closed,
    }
}
